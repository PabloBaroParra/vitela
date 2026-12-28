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
/**
 * The letter spacings the core takes (`pdf_edit::LETTER_SPACINGS_EM`), in
 * text sizes: where the steps stop. What is typed is the core's to refuse,
 * for the size the text has by then.
 */
const MIN_LETTERS_EM = -0.2;
const MAX_LETTERS_EM = 1;
/** Letters are a fraction of a point apart, where a size is many. */
const LETTERS_STEP_PT = 0.1;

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
  /** The smallest size among it, as it is and not as it is shown: it bounds the letter spacing. */
  readonly leastSize: number;
  /** What is added after each letter; less than nothing where they are drawn together. */
  readonly letters: number | 'mixed';
  readonly color: Rgb | 'mixed' | 'unknown';
  /** Of the size and of the letter spacing: the text takes both or none. */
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
  const letters = rounded(first.letterSpacingPt);
  const { color } = first;
  const sharesColor = runs.every((run) => (color && run.color ? sameColor(run.color, color) : run.color === color));
  return {
    size: runs.every((run) => rounded(run.sizePt) === size) ? size : 'mixed',
    leastSize: Math.min(...runs.map((run) => run.sizePt)),
    letters: runs.every((run) => rounded(run.letterSpacingPt) === letters) ? letters : 'mixed',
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
export function changedLook(look: TextLook, { sizePt, color, letterSpacingPt, alignment, leadingPt }: TextStyleChange): TextLook {
  const { lines } = look;
  return {
    ...look,
    size: sizePt ?? look.size,
    leastSize: sizePt ?? look.leastSize,
    // Another size leaves it as it is.
    letters: letterSpacingPt ?? look.letters,
    color: color ?? look.color,
    lines: lines && {
      ...lines,
      // Another size or letter spacing mostly leaves them aligned as they were, which only its read can say.
      // A size scales how far apart they are.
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
export function sameLook(look: TextLook, { sizePt, color, letterSpacingPt, alignment, leadingPt }: TextStyleChange): boolean {
  const same = typeof look.color === 'object' && !!color && sameColor(look.color, color);
  const { lines } = look;
  return (
    (sizePt === undefined || sizePt === look.size) &&
    (!color || same) &&
    (letterSpacingPt === undefined || letterSpacingPt === look.letters) &&
    (alignment === undefined || !!lines?.alignedAs.includes(alignment)) &&
    (leadingPt === undefined || (!!lines?.evenlySpaced && lines.leading === leadingPt))
  );
}

/** A number of the look that is typed in a field of its own. */
export type LookField = 'size' | 'letters' | 'leading';

interface FieldRule {
  /** What is typed as a value, or `null` for what is none. */
  readonly parse: (text: string) => number | null;
  /** The value `by` steps on, for text that looks like `look`, when that is known. */
  readonly step: (value: number, by: number, look: TextLook | null) => number;
  /** The one value the text has; `null` for several, or one not known. */
  readonly of: (look: TextLook) => number | null;
  /** Whether the text has one value that only the core knows yet. */
  readonly unread?: (look: TextLook) => boolean;
  readonly change: (value: number) => TextStyleChange;
  /** What to say of what is no value. */
  readonly invalid: 'content.sizeInvalid' | 'content.lettersInvalid' | 'content.spacingInvalid';
  /** Whether the value shown is an average, which only Enter gives to all of it. */
  readonly averaged?: boolean;
}

export const LOOK_FIELDS: Record<LookField, FieldRule> = {
  size: {
    parse: parseSize,
    step: stepSize,
    of: ({ size }) => (size === 'mixed' ? null : size),
    change: (sizePt) => ({ sizePt }),
    invalid: 'content.sizeInvalid',
  },
  letters: {
    parse: parseLetters,
    step: stepLetters,
    of: ({ letters }) => (letters === 'mixed' ? null : letters),
    change: (letterSpacingPt) => ({ letterSpacingPt }),
    invalid: 'content.lettersInvalid',
  },
  leading: {
    parse: (text) => {
      const points = parsePoints(text);
      return points !== null && points >= MIN_LEADING_PT ? points : null;
    },
    step: (leading, by) => rounded(Math.max(MIN_LEADING_PT, leading + by)),
    of: ({ lines }) => lines?.leading ?? null,
    unread: ({ lines }) => lines?.leading === null,
    change: (leadingPt) => ({ leadingPt }),
    invalid: 'content.spacingInvalid',
    averaged: true,
  },
};

/** The fields in the order they go in: a size bounds the letter spacing, and scales the line spacing. */
export const FIELD_ORDER: readonly LookField[] = ['size', 'letters', 'leading'];

/** The size typed as `text`, or `null` for what is none, or out of range. */
export function parseSize(text: string): number | null {
  const size = parsePoints(text);
  return size !== null && size >= MIN_SIZE_PT && size <= MAX_SIZE_PT ? size : null;
}

/** `size` a step of `by` points on, within the range. */
export function stepSize(size: number, by: number): number {
  return rounded(Math.min(MAX_SIZE_PT, Math.max(MIN_SIZE_PT, size + by)));
}

/** The letter spacing typed as `text`, none and less than that too, or `null` for what is no number. */
function parseLetters(text: string): number | null {
  // The minus sign too, as the button that takes some off has it.
  const typed = /^([+\-\u2212]?)(\d+(?:[.,]\d*)?|[.,]\d+)\s*(?:pt)?$/i.exec(text.trim());
  if (!typed) return null;
  const points = rounded(Number(typed[2]!.replace(',', '.')));
  if (!Number.isFinite(points)) return null;
  return typed[1] === '' || typed[1] === '+' ? points : rounded(-points);
}

/** `letters` `by` steps on, no further than text that looks like `look` takes it. */
function stepLetters(letters: number, by: number, look: TextLook | null): number {
  const next = rounded(letters + by * LETTERS_STEP_PT);
  if (!look) return next;
  // To the decimals it is typed with, towards none: rounded the other way it would be out of range.
  const inside = (em: number) => Math.sign(em) * (Math.floor(Math.abs(em) * look.leastSize * 100 + 1e-7) / 100);
  const stopped = Math.min(inside(MAX_LETTERS_EM), Math.max(inside(MIN_LETTERS_EM), next));
  // Text made smaller may be past the limit already: a step never goes the other way.
  return by * (stopped - letters) < 0 ? letters : stopped;
}

/** The points typed as `text` — a comma or a dot, `pt` or not. */
function parsePoints(text: string): number | null {
  const typed = /^(\d+(?:[.,]\d*)?)\s*(?:pt)?$/i.exec(text.trim())?.[1];
  return typed === undefined ? null : rounded(Number(typed.replace(',', '.')));
}

/** To the two decimals it is shown with, the same on both sides of nothing, which has no sign. */
function rounded(points: number): number {
  return (Math.sign(points) * Math.round(Math.abs(points) * 100)) / 100 + 0;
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

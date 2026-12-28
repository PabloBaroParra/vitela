// What was asked of the format painter and waits for its turn
// (`useFormatPainter`), pure. One rule: it remembers exactly what it was for,
// a text by its `Lineage` or a place on one read of a page, and is dropped,
// never given to another, once that is gone:
//
// - another read of the page (`contentKey`): an undo, a page moved;
// - its page out of the reach of the mode since: it may never be read;
// - another text selected, or none (`isSameText`, asked at its turn).
//
// The container drops it for a press that selects anything, for Escape and
// for the end of the mode.

import type { PagePoint, TextBlock } from '@vitela/core';
import { signatureOf, type Lineage } from './textLineage';

/** The Enter, or Ctrl+Alt+V, for the text an arrow goes to; `lets go` once it has it. */
export interface Gives {
  readonly letsGo: boolean;
}

/** The text the arrows came to, until its page is read. */
export interface Aim {
  readonly kind: 'aim';
  readonly pageIndex: number;
  readonly key: string;
  readonly block: TextBlock;
  readonly seen: string;
  readonly gives: Gives | null;
}

/** What an arrow counts from: the selected text, the page in view with none, or the text the last one came to. */
export type Origin =
  | { readonly kind: 'text'; readonly text: Lineage }
  | { readonly kind: 'page'; readonly pageIndex: number; readonly key: string }
  | { readonly kind: 'aim'; readonly aim: Aim };

/** What waits. `seen`: the pages in view (`View`) when it was asked for. */
export type Held =
  | { readonly kind: 'copy'; readonly arms: boolean; readonly pressed: number }
  /** A press on a page not read yet. */
  | { readonly kind: 'press'; readonly pageIndex: number; readonly key: string; readonly point: PagePoint; readonly seen: string }
  /** The block under a press is being read. */
  | { readonly kind: 'block' }
  /** Give it to `text`, or its `whole` paragraph; `lets go` once it has it. */
  | { readonly kind: 'give'; readonly text: Lineage; readonly whole: boolean; readonly letsGo: boolean; readonly seen: string }
  /** `by` texts on, or back. */
  | { readonly kind: 'step'; readonly by: number; readonly from: Origin; readonly seen: string; readonly gives: Gives | null }
  | Aim;

/** The pages as they are now. */
export interface View {
  readonly keyAt: (pageIndex: number) => string | undefined;
  /** Whether the mode reads the page: it is in view, or beside it. */
  readonly wants: (pageIndex: number) => boolean;
  /** Tells which pages are in view. */
  readonly seen: string;
}

/** The page `held` is on, and the read it is good for (`null`: its text says). */
function placeOf(held: Held): { readonly pageIndex: number; readonly key: string | null } | null {
  if (held.kind === 'copy' || held.kind === 'block') return null;
  const at = held.kind === 'give' ? held : held.kind === 'step' ? (held.from.kind === 'aim' ? held.from.aim : held.from) : held;
  if (!('text' in at)) return at;
  const { current } = at.text;
  return current && { pageIndex: current.pageIndex, key: null };
}

/** Whether what `held` was for is gone from the pages. */
export function isGone(held: Held, { keyAt, wants, seen }: View): boolean {
  // The core answers for these, whatever becomes of the pages.
  if (held.kind === 'copy' || held.kind === 'block') return false;
  const place = placeOf(held);
  if (!place) return true;
  if (place.key !== null && keyAt(place.pageIndex) !== place.key) return true;
  // The pages not moved since, it was asked for from afar, or they are about to come to it.
  return !wants(place.pageIndex) && held.seen !== seen;
}

/** Whether both are the same text of the same read; with none selected, both are none. */
export function isSameText(a: Lineage | null, b: Lineage | null): boolean {
  if (!a || !b) return a === b;
  return a.current !== null && b.current !== null && signatureOf(a.current) === signatureOf(b.current);
}

/** Whether `held` gives the format, once its turn comes: a save waits for it. */
export function isWaiting(held: Held | null): boolean {
  if (!held || held.kind === 'copy') return false;
  return held.kind === 'step' || held.kind === 'aim' ? held.gives !== null : true;
}

/** `held` once an arrow `by` is pressed: arrows add up, from the text the last one came to or from `origin`. */
export function arrowed(held: Held | null, by: number, origin: Origin, seen: string): Held | null {
  if (held?.kind === 'aim') return { kind: 'step', by, from: { kind: 'aim', aim: { ...held, gives: null } }, seen, gives: null };
  if (held?.kind !== 'step') return { kind: 'step', by, from: origin, seen, gives: null };
  if (held.by + by !== 0) return { ...held, by: held.by + by, gives: null };
  return held.from.kind === 'aim' ? held.from.aim : null;
}

/** `held` giving the format to where its arrows go; `null` when it is no arrow. */
export function withGive(held: Held | null, letsGo: boolean): Held | null {
  return held?.kind === 'step' || held?.kind === 'aim' ? { ...held, gives: { letsGo } } : null;
}

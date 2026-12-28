// Snapping what is dragged in "Edit content" to what is on its page, and the
// straight drag with Shift, pure. All in the page as it is drawn, in points
// from its top left corner: a turned page, or one whose box begins elsewhere,
// needs nothing, and a drag that snaps ends on the line itself, not on the
// pixel the pointer was on.
//
// The rule is the Linux shell's (`content_edit/snap.rs`): each axis by
// itself, any edge to any edge of another item, the nearest within 8 px of the
// screen at any zoom; the axis of a straight drag is where the pointer went
// further from the press, decided anew at each move. Added here: the edges of
// the page, and centre to centre (another item's, or the page's). An edge
// never snaps to a centre: they are too many to be of help. What snaps when
// is for the views.

import type { ContentItem, PageContent, PageRect, PageSize } from '@vitela/core';
import { contentItems } from './contentModel';
import { MIN_IMAGE_PT, resizedFrom, sidesOf, type ImageHandle } from './images';

/** How near a line pulls what a mouse or a pen drags, in CSS px: Linux's `SNAP_REACH_PX`. */
export const SNAP_REACH_PX = 8;
/** The same for a finger, which is not as steady. */
export const SNAP_REACH_TOUCH_PX = 12;
/** Two lines nearer to each other than this, in points, are as near. */
const TIE_PT = 1e-6;

/** Along one axis, in order: where edges are, and where centres are. */
interface AxisLines {
  readonly edges: Float64Array;
  readonly centres: Float64Array;
}
export interface SnapLines {
  /** Upright lines. */
  readonly x: AxisLines;
  /** Level lines. */
  readonly y: AxisLines;
}

/** The lines a drag is on now, to be drawn: an upright one at `x`, a level one at `y`. */
export interface Guides {
  readonly x: number | null;
  readonly y: number | null;
}
export const NO_GUIDES: Guides = { x: null, y: null };

/** Where a box is: the point of it `atX, atY` along its sides (0 where they begin, 1 where they end) is at `x, y`. */
export interface Place {
  readonly x: number;
  readonly y: number;
  readonly atX: number;
  readonly atY: number;
}

/** How far `box` is from `place`. */
export function wayTo({ x, y, atX, atY }: Place, box: PageRect): { readonly dx: number; readonly dy: number } {
  return { dx: x - (box.left + atX * box.width), dy: y - (box.top + atY * box.height) };
}

/** The keys that change a drag while they are held: Shift keeps it straight, Alt lets go of the lines. */
export interface DragKeys {
  readonly shiftKey: boolean;
  readonly altKey: boolean;
}

/** A page something is dragged on: what was read of it, if anything, and its sides as drawn. */
export interface SnapPage extends Pick<PageSize, 'widthPt' | 'heightPt'> {
  readonly content: PageContent | null;
}

/** What `moving` can snap to on its page. To be gathered once for a drag. */
export function snapLines(content: PageContent | null, page: Pick<PageSize, 'widthPt' | 'heightPt'>, moving: readonly ContentItem[]): SnapLines {
  const keyOf = (item: ContentItem) => `${item.kind}:${item.id}`;
  const dragged = new Set(moving.map(keyOf));
  const others = content ? contentItems(content).filter((item) => !dragged.has(keyOf(item))) : [];
  const along = (side: number, spanOf: (rect: PageRect) => readonly [number, number]): AxisLines => {
    const spans = [[0, side] as const, ...others.map((item) => spanOf(item.rect))];
    // A line off the page could not be seen.
    const sorted = (at: number[]) => Float64Array.from(at.filter((line) => line >= 0 && line <= side)).sort();
    return { edges: sorted(spans.flatMap(([start, size]) => [start, start + size])), centres: sorted(spans.map(([start, size]) => start + size / 2)) };
  };
  return { x: along(page.widthPt, (rect) => [rect.left, rect.width]), y: along(page.heightPt, (rect) => [rect.top, rect.height]) };
}

/** A line met, and how far it is from what met it. */
interface Match {
  readonly line: number;
  readonly by: number;
  /** What met it, as in `Place`. */
  readonly at?: number;
}

/** The nearest of `lines` to `at` within `reach`; of two as near, the first. */
function nearest(lines: Float64Array, at: number, reach: number): Match | null {
  let [low, high] = [0, lines.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (lines[middle]! < at) low = middle + 1;
    else high = middle;
  }
  const near = [lines[low - 1], lines[low]].map((line) => (line === undefined ? null : { line, by: line - at }));
  return nearer(near, reach);
}

/** The nearest of `matches` within `reach`; of those as near, the first. */
function nearer(matches: readonly (Match | null)[], reach: number): Match | null {
  let best: Match | null = null;
  for (const match of matches) {
    if (match && Math.abs(match.by) <= reach && (!best || Math.abs(match.by) < Math.abs(best.by) - TIE_PT)) best = match;
  }
  return best;
}

/** The line a span moved to `start` meets. */
function met({ edges, centres }: AxisLines, start: number, size: number, reach: number): Match | null {
  const of = (lines: Float64Array, at: number) => {
    const match = nearest(lines, start + at * size, reach);
    return match && { ...match, at };
  };
  return nearer([of(edges, 0), of(edges, 1), of(centres, 0.5)], reach);
}

/** Where a drag has a box: how far it goes, the lines it is on, and the place that is, by the part of it on each line. */
export interface Moved {
  readonly dx: number;
  readonly dy: number;
  readonly guides: Guides;
  readonly to: Place;
}

/** Where `box` goes when the pointer has gone `dx, dy`: all in points, `reach` too. */
export function snapMove(box: PageRect, lines: SnapLines, dx: number, dy: number, reach: number, { shiftKey, altKey }: DragKeys): Moved {
  const across = !shiftKey || Math.abs(dx) >= Math.abs(dy);
  const down = !shiftKey || !across;
  const x = across && !altKey ? met(lines.x, box.left + dx, box.width, reach) : null;
  const y = down && !altKey ? met(lines.y, box.top + dy, box.height, reach) : null;
  const by = { dx: across ? dx + (x?.by ?? 0) : 0, dy: down ? dy + (y?.by ?? 0) : 0 };
  return {
    ...by,
    guides: { x: x?.line ?? null, y: y?.line ?? null },
    to: { x: x?.line ?? box.left + by.dx, y: y?.line ?? box.top + by.dy, atX: x?.at ?? 0, atY: y?.at ?? 0 },
  };
}

/** Whether a side asked to be `asked` may be `size` instead: no smaller than a handle makes an image. */
const fits = (size: number, asked: number) => size >= Math.min(MIN_IMAGE_PT, asked);

/**
 * The box `was` gets from `handle`, which asked for `asked`: the sides it moves
 * go to an edge within `reach`. With `keep` (its proportions) one side does and
 * the other follows, never further than `reach` from where the pointer has it.
 */
export function snapSize(was: PageRect, asked: PageRect, handle: ImageHandle, lines: SnapLines, reach: number, keep: boolean): { readonly rect: PageRect; readonly guides: Guides } {
  const sides = sidesOf(handle);
  const side = (way: -1 | 0 | 1, axis: AxisLines, start: number, size: number, original: number) => {
    const match = way === 0 || original === 0 ? null : nearest(axis.edges, way < 0 ? start : start + size, reach);
    if (!match) return null;
    const snapped = size + way * match.by;
    return fits(snapped, size) ? { ...match, size: snapped } : null;
  };
  let x = side(sides.x, lines.x, asked.left, asked.width, was.width);
  let y = side(sides.y, lines.y, asked.top, asked.height, was.height);
  let [width, height] = [x?.size ?? asked.width, y?.size ?? asked.height];
  if (keep) {
    /** The match, as far as it takes the side that follows, `size` long then, if that is further. */
    const following = (match: Match | null, size: number, asked: number): Match | null =>
      match && fits(size, asked) ? { line: match.line, by: Math.max(Math.abs(match.by), Math.abs(size - asked)) } : null;
    const byWidth = following(x, (was.height * width) / was.width, asked.height);
    const byHeight = following(y, (was.width * height) / was.height, asked.width);
    const best = nearer([byWidth, byHeight], reach);
    if (!best || best !== byWidth) x = null;
    if (!best || best !== byHeight) y = null;
    if (x) [width, height] = [x.size, (was.height * x.size) / was.width];
    else if (y) [width, height] = [(was.width * y.size) / was.height, y.size];
    else [width, height] = [asked.width, asked.height];
  }
  if (!x && !y) return { rect: asked, guides: NO_GUIDES };
  return { rect: resizedFrom(was, sides, width, height), guides: { x: x?.line ?? null, y: y?.line ?? null } };
}

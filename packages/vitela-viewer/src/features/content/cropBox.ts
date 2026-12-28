// Cropping an image in the "Edit content" mode, pure: the part in sight, what
// dragging a side or a corner hides, where the handles go, and how a length is
// written and read.
//
// All of it goes along the image and not along the page: the whole image is
// the four corners the core gives (`cropOffer`), so one that is turned, or
// that leans, is dragged by its own sides. What a side is called is the
// core's too.

import type { CropSides, PagePoint } from '@vitela/core';
import type { Locale } from '../../i18n/locale';

/** Corners, from the one called top left on clockwise. */
export type Quad = readonly [PagePoint, PagePoint, PagePoint, PagePoint];
export type CropHandle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';
export type CropSide = keyof CropSides;

export const CROP_SIDES: readonly CropSide[] = ['left', 'top', 'right', 'bottom'];
export const NOTHING_HIDDEN: CropSides = { left: 0, top: 0, right: 0, bottom: 0 };

/** The side of a handle's target, in CSS px: what a finger needs. */
export const TARGET_PX = 44;

/** Each handle's place: how far along the image's width and height, and the way out of it. */
const PLACES = {
  nw: [0, 0],
  n: [0.5, 0],
  ne: [1, 0],
  e: [1, 0.5],
  se: [1, 1],
  s: [0.5, 1],
  sw: [0, 1],
  w: [0, 0.5],
} as const satisfies Record<CropHandle, readonly [number, number]>;

/** The image's own edges: how long they are, and one point along each. */
function edgesOf([origin, across, , down]: Quad) {
  const edge = (to: PagePoint) => {
    const length = Math.hypot(to.x - origin.x, to.y - origin.y);
    return { length, x: (to.x - origin.x) / length, y: (to.y - origin.y) / length };
  };
  return { width: edge(across), height: edge(down) };
}

/** What stays in sight of the whole image `whole`. */
export function shownPart(whole: Quad, { left, top, right, bottom }: CropSides): Quad {
  const { width, height } = edgesOf(whole);
  const at = (along: number, down: number): PagePoint => ({
    x: whole[0].x + along * width.x + down * height.x,
    y: whole[0].y + along * width.y + down * height.y,
  });
  const [end, foot] = [width.length - right, height.length - bottom];
  return [at(left, top), at(end, top), at(end, foot), at(left, foot)];
}

/** What is hidden once `handle`, with `hidden` hidden, goes `dx, dy` points over the page. */
export function dragged(whole: Quad, hidden: CropSides, handle: CropHandle, dx: number, dy: number, least: number): CropSides {
  const { width, height } = edgesOf(whole);
  // How far that is along each edge: they are square to each other but for an image that leans.
  const across = width.x * height.y - width.y * height.x;
  const along = (dx * height.y - dy * height.x) / across;
  const down = (width.x * dy - width.y * dx) / across;
  const side = (from: number, by: number, facing: number, length: number) => {
    // A hair under the most the core takes: the two are not worked out the same way.
    const most = Math.max(0, length * (1 - least) - facing - length * 1e-6);
    const to = Math.min(most, Math.max(0, from + by));
    return tenths(to) === 0 ? 0 : to;
  };
  const { left, top, right, bottom } = hidden;
  const [u, v] = PLACES[handle];
  return {
    left: u === 0 ? side(left, along, right, width.length) : left,
    top: v === 0 ? side(top, down, bottom, height.length) : top,
    right: u === 1 ? side(right, -along, left, width.length) : right,
    bottom: v === 1 ? side(bottom, -down, top, height.length) : bottom,
  };
}

/** Whether enough of the image stays in sight. */
export function fits(whole: Quad, { left, top, right, bottom }: CropSides, least: number): boolean {
  const { width, height } = edgesOf(whole);
  const enough = (length: number, hidden: number) => length - hidden >= length * least * (1 - 1e-6);
  return enough(width.length, left + right) && enough(height.length, top + bottom);
}

/** A handle over the page, in CSS px. */
export interface PlacedHandle {
  readonly handle: CropHandle;
  /** The middle of its target. */
  readonly x: number;
  readonly y: number;
  /** The place on the image's edge it stands for. */
  readonly dot: PagePoint;
}

/** How far out the targets of an edge this long go, so that those along it are apart. */
const outwards = (length: number) => Math.min(TARGET_PX / 2, Math.max(0, TARGET_PX - length / 2));

/** The handles of what is in sight: a side's only where its target has room between the corners', or while it is `held`. */
export function cropHandles(whole: Quad, hidden: CropSides, scale: number, held: CropHandle | null = null): PlacedHandle[] {
  const { width, height } = edgesOf(whole);
  const [origin] = shownPart(whole, hidden);
  const w = (width.length - hidden.left - hidden.right) * scale;
  const h = (height.length - hidden.top - hidden.bottom) * scale;
  const [ox, oy] = [outwards(w), outwards(h)];
  const handles: PlacedHandle[] = [];
  for (const [handle, [u, v]] of Object.entries(PLACES) as [CropHandle, readonly [number, number]][]) {
    const room = (u !== 0.5 || w + 2 * ox >= 2 * TARGET_PX) && (v !== 0.5 || h + 2 * oy >= 2 * TARGET_PX);
    if (!room && handle !== held) continue;
    const at = (along: number, down: number): PagePoint => ({
      x: origin.x * scale + along * width.x + down * height.x,
      y: origin.y * scale + along * width.y + down * height.y,
    });
    const out = at(u * w + (2 * u - 1) * ox, v * h + (2 * v - 1) * oy);
    handles.push({ handle, ...out, dot: at(u * w, v * h) });
  }
  return handles;
}

/** How far the image is turned on the page, in degrees clockwise. */
export function turnOf(whole: Quad): number {
  const { width } = edgesOf(whole);
  return (Math.atan2(width.y, width.x) * 180) / Math.PI;
}

/** The upright box around `quad`. */
export function boxOf(quad: Quad) {
  const xs = quad.map(({ x }) => x);
  const ys = quad.map(({ y }) => y);
  const [left, top] = [Math.min(...xs), Math.min(...ys)];
  return { left, top, width: Math.max(...xs) - left, height: Math.max(...ys) - top };
}

/** A length to the precision of the fields. */
const tenths = (length: number) => Math.round(length * 10) / 10;

/** Whether the fields would say the same of both. */
export function sameLengths(one: CropSides, other: CropSides): boolean {
  return CROP_SIDES.every((side) => tenths(one[side]) === tenths(other[side]));
}

/** `points` as a field writes it. */
export function shownLength(points: number, locale: Locale): string {
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 1, useGrouping: false }).format(tenths(points) || 0);
}

/** The points typed, or `null` when they are no length. */
export function parseLength(text: string): number | null {
  const digits = text.trim().replace(',', '.');
  if (!/^(\d+\.?\d*|\.\d+)$/.test(digits)) return null;
  const points = Number(digits);
  return Number.isFinite(points) ? points : null;
}

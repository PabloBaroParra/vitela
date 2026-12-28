// The place and the size typed for the selected content, pure: what a value
// makes of its box, when that is refused, where the middle of the page is,
// and the edit that puts it there.
//
// The rules are the Linux shell's (`inspector/frame.rs`, `inspector/center`),
// but that a shape may be as small as 1 pt, where its handles stop here, and
// not 4. The box is the one the pages are drawn in: points from the top left
// corner of the page as seen, X to the right and Y down, so a turned page
// needs nothing.

import type { ContentItem, ContentMembers, Edit, PageRect, PageSize } from '@vitela/core';
import { MIN_IMAGE_PT } from './images';
import { isFlat, MIN_PATH_PT } from './paths';
import { boundsOf } from './selection';

export type FrameField = keyof PageRect;
export const FRAME_FIELDS: readonly FrameField[] = ['left', 'top', 'width', 'height'];
export type CentreWay = 'horizontal' | 'vertical';
/** What is selected: only an image or a shape alone takes a size. */
export type FrameKind = ContentItem['kind'] | 'group';

type Sides = Pick<PageSize, 'widthPt' | 'heightPt'>;

/** The largest side a PDF page can have (ISO 32000-1, Annex C). */
export const MAX_SIDE_PT = 14_400;
/** How far off the middle still counts as centred: over what reading a moved box again drifts. */
const CENTRED_PT = 0.01;

/** The smallest side a typed size may give: what a handle stops at. */
export const minSide = (kind: FrameKind) => (kind === 'path' ? MIN_PATH_PT : MIN_IMAGE_PT);

/** `was` with `field` at `value`; with `keep`, the other side goes along in proportion, unless one is flat. */
export function editedBox(was: PageRect, field: FrameField, value: number, keep: boolean): PageRect {
  const now = { ...was, [field]: value };
  if (!keep || isFlat(was.width) || isFlat(was.height)) return now;
  if (field === 'width') return { ...now, height: (was.height * value) / was.width };
  if (field === 'height') return { ...now, width: (was.width * value) / was.height };
  return now;
}

/** Why `was` cannot become `now`: a side is out of range, or nothing of it would be left on the page. */
export function refusalOf(kind: FrameKind, was: PageRect, now: PageRect, page: Sides): 'size' | 'offPage' | null {
  const fits = (from: number, to: number) => to === from || (!isFlat(from) && to >= Math.min(minSide(kind), from) && to <= MAX_SIDE_PT);
  if (!fits(was.width, now.width) || !fits(was.height, now.height)) return 'size';
  const { left, top, width, height } = now;
  return left <= page.widthPt && left + width >= 0 && top <= page.heightPt && top + height >= 0 ? null : 'offPage';
}

/** `box` in the middle of `page` one way; `null` when it is there. */
export function centredBox(box: PageRect, way: CentreWay, page: Sides): PageRect | null {
  const across = way === 'horizontal';
  const by = across ? (page.widthPt - box.width) / 2 - box.left : (page.heightPt - box.height) / 2 - box.top;
  if (Math.abs(by) < CENTRED_PT) return null;
  return across ? { ...box, left: box.left + by } : { ...box, top: box.top + by };
}

/** `now` changed as a drag of a handle changed `was` into `to`: its sides in the same proportion. */
export function resizedAs(was: PageRect, to: PageRect, now: PageRect): PageRect {
  const across = isFlat(was.width) ? 1 : now.width / was.width;
  const down = isFlat(was.height) ? 1 : now.height / was.height;
  if (now.left === was.left && now.top === was.top && across === 1 && down === 1) return to;
  return { left: now.left + (to.left - was.left) * across, top: now.top + (to.top - was.top) * down, width: to.width * across, height: to.height * down };
}

/** The box around `items`: the very box of one alone. */
export const boxOf = (items: readonly ContentItem[]): PageRect | null => (items.length === 1 ? items[0]!.rect : boundsOf(items));

const sameSize = (a: PageRect, b: PageRect) => a.width === b.width && a.height === b.height;

/** `items` once the box around them is `to`: moved together, or the one resized. */
export function movedItems(items: readonly ContentItem[], to: PageRect): ContentItem[] {
  const was = boxOf(items) ?? to;
  const [dx, dy] = [to.left - was.left, to.top - was.top];
  return items.map((item) => {
    const { left, top, width, height } = item.rect;
    const rect = sameSize(was, to) ? { left: left + dx, top: top + dy, width, height } : to;
    return { ...item, rect };
  });
}

/** The edit that takes the box around `items`, called `members`, to `to`: what a drag of them, or of a handle, asks for. */
export function frameEdit(page: number, members: ContentMembers, items: readonly ContentItem[], grouped: boolean, to: PageRect): Edit {
  const was = boxOf(items) ?? to;
  const by = { dx: to.left - was.left, dy: to.top - was.top };
  const [item] = items;
  if (grouped || items.length !== 1 || !item) return { kind: 'moveContentSelection', page, members, ...by };
  const resized = !sameSize(was, to);
  if (item.kind === 'image') {
    const imageId = members.imageIds[0]!;
    return resized ? { kind: 'resizeImage', page, imageId, rect: to } : { kind: 'moveImage', page, imageId, ...by };
  }
  if (item.kind === 'path') {
    const pathId = members.pathIds[0]!;
    return resized ? { kind: 'resizePath', page, pathId, rect: to } : { kind: 'movePath', page, pathId, ...by };
  }
  return { kind: 'moveTextRun', page, runId: members.runIds[0]!, ...by };
}

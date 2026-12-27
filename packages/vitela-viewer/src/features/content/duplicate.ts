// Where a copy of the selected content lands (the Linux shell's Ctrl+D, its
// `content_edit/duplicate.rs`): one step right and down as the page is drawn
// — the step a duplicated annotation takes — kept on the page. Pure.

import type { ContentClip, PagePoint, PageRect, PageSize } from '@vitela/core';
import { DUPLICATE_STEP_PT } from '../annotations/editBuilds';

/** Where a copy is drawn (`rect`), and the point a paste of its clip takes for that (`at`). */
export interface Landing {
  readonly at: PagePoint;
  readonly rect: PageRect;
}

/** Where a copy of `clip` lands on `page`, the page it was copied from. */
export function duplicateLanding(clip: ContentClip, page: PageSize): Landing {
  const { left, top, width, height } = clip.rect;
  const rect = { left: kept(left, width, page.widthPt), top: kept(top, height, page.heightPt), width, height };
  return { at: clipCorner(rect, page.rotationDegrees), rect };
}

/**
 * `start` one step on, for content `extent` long on a page `room` long. Never
 * past an edge the original was inside of; one already hanging over an edge
 * keeps its own place as the limit, so its copy never jumps more than the step.
 */
function kept(start: number, extent: number, room: number): number {
  const last = Math.max(room - extent, start);
  return Math.min(start + DUPLICATE_STEP_PT, last);
}

/** The corner of a box drawn at `rect` that is its top-left before the page's turn: what a paste hangs from (`pastedRect`). */
function clipCorner({ left, top, width, height }: PageRect, rotationDegrees: number): PagePoint {
  const right = left + width;
  const bottom = top + height;
  switch (rotationDegrees) {
    case 90:
      return { x: right, y: top };
    case 180:
      return { x: right, y: bottom };
    case 270:
      return { x: left, y: bottom };
    default:
      return { x: left, y: top };
  }
}

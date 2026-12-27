// Where the selection's floating toolbar goes, in the pages' content
// coordinates (CSS px): above the first selected line, else below the last,
// else beside the selection, always inside what the scroller shows. Pure, so
// it is tested without a browser.

import type { Point, Rect } from '../viewer/layout';
import { boundingBox } from './pageRects';

/** Between the toolbar and the selected text. */
export const TOOLBAR_GAP = 8;
/** Kept free between the toolbar and the edges of the view. */
export const VIEW_MARGIN = 8;

type Size = Pick<Rect, 'width' | 'height'>;

/** Whether any of the selection's box shows in `view`. */
export function inView(lines: readonly Rect[], view: Rect): boolean {
  const box = boundingBox(lines);
  return (
    !!box &&
    box.left < view.left + view.width &&
    view.left < box.left + box.width &&
    box.top < view.top + view.height &&
    view.top < box.top + box.height
  );
}

const bottomOf = (line: Rect) => line.top + line.height;

/** `at`, moved as little as keeps `length` inside the view's axis; one that does not fit starts at its near edge. */
function clamp(at: number, length: number, start: number, size: number): number {
  return Math.max(start + VIEW_MARGIN, Math.min(at, start + size - VIEW_MARGIN - length));
}

/** The top left corner of a toolbar of `size` for a selection of `lines` (at least one), some of it in `view`. */
export function placeToolbar(lines: readonly Rect[], view: Rect, size: Size): Point {
  const box = boundingBox(lines)!;
  // Compared with each other, not with the box: its height is a rounded difference, so no line may match it.
  const first = lines.reduce((a, b) => (b.top < a.top ? b : a));
  const last = lines.reduce((a, b) => (bottomOf(b) > bottomOf(a) ? b : a));
  const centred = (line: Rect) => clamp(line.left + (line.width - size.width) / 2, size.width, view.left, view.width);

  const above = box.top - TOOLBAR_GAP - size.height;
  if (above >= view.top + VIEW_MARGIN) return { x: centred(first), y: above };
  const below = bottomOf(last) + TOOLBAR_GAP;
  if (below + size.height <= view.top + view.height - VIEW_MARGIN) return { x: centred(last), y: below };

  // The selection takes the view's whole height: beside it, or over it when it is as wide too.
  const y = clamp(box.top, size.height, view.top, view.height);
  const right = box.left + box.width + TOOLBAR_GAP;
  if (right + size.width <= view.left + view.width - VIEW_MARGIN) return { x: Math.max(right, view.left + VIEW_MARGIN), y };
  const left = box.left - TOOLBAR_GAP - size.width;
  if (left >= view.left + VIEW_MARGIN) return { x: left, y };
  return { x: centred(first), y };
}

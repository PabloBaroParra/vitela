// What a drag of an item and a drag of one of its handles share: how far the
// pointer has gone over the page, also when the page scrolls under it, the
// lines of the page it may snap to, gathered once, and the keys that change
// the drag while the pointer rests.

import { useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import type { ContentItem, PagePoint } from '@vitela/core';
import { toPagePoint } from '../text/pageRects';
import { snapLines, SNAP_REACH_PX, SNAP_REACH_TOUCH_PX, type DragKeys, type SnapLines, type SnapPage } from './snapping';
import { isDrag } from './textRuns';

type At = Pick<PointerEvent, 'clientX' | 'clientY'>;

/** A press a drag may follow. */
export interface Grip {
  /** The page it is on: its box goes with it when it scrolls. */
  readonly page: Element;
  /** Where on the page, in its points: the same place at any zoom. */
  readonly place: PagePoint;
  /** Where the pointer was then, in client px. */
  readonly from: At;
  /** How near a line pulls what is dragged, in CSS px. */
  readonly reach: number;
  /** Where the pointer was last seen. */
  last: At;
}

export function gripOf({ currentTarget, clientX, clientY, pointerType }: At & { readonly currentTarget: Element; readonly pointerType: string }, scale: number): Grip {
  const page = currentTarget.closest('.content-layer') ?? currentTarget;
  const from = { clientX, clientY };
  return { page, place: placeOf(page, from, scale), from, reach: pointerType === 'touch' ? SNAP_REACH_TOUCH_PX : SNAP_REACH_PX, last: from };
}

function placeOf(page: Element, { clientX, clientY }: At, scale: number): PagePoint {
  const { left, top } = page.getBoundingClientRect();
  return toPagePoint(clientX - left, clientY - top, scale);
}

/**
 * How far over the page the pointer has gone since `grip` began, in points;
 * `null` while that is a press. Only the pointer begins a drag (`begun`), never
 * a page that scrolls or is zoomed under it; `isBack`: it is where it began.
 */
export function travelOf({ page, place, from, last }: Grip, scale: number, begun: boolean): { readonly dx: number; readonly dy: number; readonly isBack: boolean } | null {
  if (!begun && !isDrag(last.clientX - from.clientX, last.clientY - from.clientY)) return null;
  const at = placeOf(page, last, scale);
  const [dx, dy] = [at.x - place.x, at.y - place.y];
  return { dx, dy, isBack: !isDrag(dx * scale, dy * scale) };
}

/** Gathers what `moving` can snap to on `page` the first time it is asked, and keeps it while they are the same. */
export function useSnapLines(page: SnapPage | undefined, moving: readonly ContentItem[] | ContentItem | null): () => SnapLines | null {
  const { content, widthPt, heightPt } = page ?? {};
  return useMemo(() => {
    let lines: SnapLines | null = null;
    return () => {
      if (widthPt === undefined || heightPt === undefined || !moving) return null;
      return (lines ??= snapLines(content ?? null, { widthPt, heightPt }, 'kind' in moving ? [moving] : moving));
    };
  }, [content, widthPt, heightPt, moving]);
}

/**
 * Calls `onKeys` when Shift or Alt goes down or up, which says whether a drag
 * is under way: what is drawn is always what letting go would leave. Alt is then
 * the drag's: the browser would take the keyboard to its menu. It listens at all
 * times: begun with the drag, a key pressed before that is drawn would be lost.
 */
export function useDragKeys(onKeys: (keys: DragKeys) => boolean): void {
  const now = useRef(onKeys);
  useLayoutEffect(() => {
    now.current = onKeys;
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Alt' && event.key !== 'Shift') return;
      if (now.current(event) && event.key === 'Alt') event.preventDefault();
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKey, true);
    };
  }, []);
}

// Zoom state of the viewer: buttons, keys and fit width zoom around the
// viewport centre, fit page shows the page in view whole, Ctrl/⌘+wheel zooms
// around the pointer, and a plain wheel is left to scroll. A fit stays on, as
// on Linux: `useKeepFit` fits again when the viewport or the pages change,
// until any other zoom is asked for. The anchoring math is `zoomAround` (zoom.ts); this hook only
// applies its scroll once React has laid the new zoom out.
//
// Until then it reports that scroll as `pendingScroll`, so the viewer can
// lay out the zoom's commit at the scroll it is about to get. Call it before
// any hook that reads the scroller's scroll in a layout effect: its own
// layout effect must write the scroll first.

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import type { PageSize } from '@vitela/core';
import type { Anchor, Point } from './layout';
import type { ScrollMetrics } from './useScrollMetrics';
import {
  centredOn,
  centreOf,
  fitZoom,
  initialZoom,
  wheelZoom,
  zoomAround,
  zoomIn,
  zoomOut,
  type Fit,
  type Size,
  type ZoomView,
} from './zoom';

interface ZoomState {
  readonly zoom: number;
  /** The scroll this zoom still has to apply; `null` once applied. */
  readonly scroll: Point | null;
  /** The fit that is on; `null` for a zoom of its own. */
  readonly fit: Fit | null;
}

/**
 * The fit that is on and the place it keeps in the middle of the view. The
 * place is on the pages (a page, and how far down it), never a scroll: a
 * scroll means nothing without the zoom and the size it was read at, and the
 * browser changes it by itself when either does.
 */
interface Following {
  readonly fit: Fit;
  readonly place: Anchor;
  /** What it was last fitted to: the viewport, and the scroller's own size, scrollbars included. */
  readonly size: Size;
  readonly box: string;
  readonly pages: readonly PageSize[];
  /** Whether it then grew, into the room of a scrollbar that went. */
  readonly grew: boolean;
}

const boxOf = (element: HTMLElement) => `${element.offsetWidth}x${element.offsetHeight}`;
const sizeOf = (element: HTMLElement): Size => ({ width: element.clientWidth, height: element.clientHeight });
/** Ignore float noise when deciding whether a fit is still right. */
const EPSILON = 1e-6;

export function useViewerZoom(scroller: RefObject<HTMLElement | null>, pages: readonly PageSize[]) {
  // A fresh object per request, even when the zoom does not change (Fit
  // width twice, Ctrl+wheel at a limit): React then always commits it and
  // the layout effect below always applies, and clears, its scroll.
  const [view, setView] = useState<ZoomState>({ zoom: 1, scroll: null, fit: null });
  const { zoom, fit } = view;
  // Wheel events can arrive faster than React commits: each one builds on
  // the zoom and scroll the previous one asked for, not on stale DOM values.
  const target = useRef(1);
  const pendingScroll = useRef<Point | null>(null);
  /** The zoom the pages are drawn at: `target` can be ahead of it. */
  const drawn = useRef(zoom);
  useLayoutEffect(() => {
    drawn.current = zoom;
  });

  const following = useRef<Following | null>(null);
  /** Where the scroller ended up when it was last scrolled here: anywhere else, the reader scrolled it. */
  const landed = useRef<Point>({ x: 0, y: 0 });
  /** The scroller has no size (its host hides it): what it reads then is not the reader's. */
  const hidden = useRef(false);

  const apply = useCallback((next: ZoomView, follow: Following | null) => {
    target.current = next.zoom;
    pendingScroll.current = next.scroll;
    following.current = follow;
    setView({ ...next, fit: follow?.fit ?? null });
  }, []);

  /** The zoom and scroll asked for last. */
  const asked = useCallback(
    (element: HTMLElement): ZoomView => ({
      zoom: target.current,
      scroll: pendingScroll.current ?? { x: element.scrollLeft, y: element.scrollTop },
    }),
    [],
  );

  const zoomTo = useCallback(
    (next: number, pointer?: Point) => {
      const element = scroller.current;
      if (!element) return;
      const viewport = sizeOf(element);
      const centre = { x: viewport.width / 2, y: viewport.height / 2 };
      apply(zoomAround(pages, viewport, asked(element), next, pointer ?? centre), null);
    },
    [scroller, pages, apply, asked],
  );
  const stepIn = useCallback(() => zoomTo(zoomIn(target.current)), [zoomTo]);
  const stepOut = useCallback(() => zoomTo(zoomOut(target.current)), [zoomTo]);

  /** Turns `fit` on: Fit width about the middle of the view, Fit page with page `pageIndex` whole in it. */
  const fitTo = useCallback(
    (fit: Fit, pageIndex: number) => {
      const element = scroller.current;
      if (!element) return;
      const size = sizeOf(element);
      const page = { page: pageIndex, x: 0.5, y: 0.5 };
      const place = fit === 'page' ? page : (centreOf(pages, size, asked(element)) ?? page);
      apply(centredOn(pages, size, fitZoom(fit, pages, size), place), { fit, place, size, box: boxOf(element), pages, grew: false });
    },
    [scroller, pages, apply, asked],
  );

  /**
   * Keeps the fit that is on, if one is: fits again when the viewport or the
   * pages are not those it was fitted to, and otherwise takes the place the
   * reader scrolled to.
   *
   * The fit itself can bring a scrollbar or take it away, which changes the
   * viewport: once per size and pages it may grow into the room that leaves.
   * If that brings the scrollbar back it goes back to the smaller fit, and
   * stays there. So it ends: after that one time it only ever gets smaller.
   */
  const refit = useCallback(() => {
    const element = scroller.current;
    const was = following.current;
    if (!element || !was) return;
    const size = sizeOf(element);
    if (size.width <= 0 || size.height <= 0) {
      hidden.current = true;
      return;
    }
    const shown = hidden.current;
    hidden.current = false;
    const resized = shown || was.size.width !== size.width || was.size.height !== size.height;
    if (!resized && was.pages === pages) {
      const { scrollLeft: x, scrollTop: y } = element;
      if (pendingScroll.current || (Math.abs(x - landed.current.x) < 1 && Math.abs(y - landed.current.y) < 1)) return;
      landed.current = { x, y };
      following.current = { ...was, place: centreOf(pages, size, asked(element)) ?? was.place };
      return;
    }
    const box = boxOf(element);
    const again = !shown && was.box === box && was.pages === pages;
    const fitting = fitZoom(was.fit, pages, size);
    const next = again && was.grew ? Math.min(fitting, target.current) : fitting;
    const now = { ...was, size, box, pages, grew: again && (was.grew || next > target.current + EPSILON) };
    // An edit that changes no size, or a view only taller or shorter at fit
    // width: the pages stay where they are, as at any other zoom.
    const stays = !resized || (was.fit === 'width' && !shown && !again);
    if (stays && Math.abs(next - target.current) < EPSILON) {
      const view = asked(element);
      landed.current = view.scroll;
      following.current = { ...now, place: centreOf(pages, size, view) ?? was.place };
      return;
    }
    apply(centredOn(pages, size, next, was.place), now);
  }, [scroller, pages, apply, asked]);

  /**
   * To be called whenever the editor itself scrolled the pages (to a match, a
   * page, a field…), right after: that is the place to keep now. A size that
   * changes in the same commit would pass the jump off as the browser's own
   * scroll, and a zoom still to be drawn would scroll back over it.
   */
  const jumped = useCallback(() => {
    const element = scroller.current;
    if (!element) return;
    const size = sizeOf(element);
    const scroll = { x: element.scrollLeft, y: element.scrollTop };
    const place = centreOf(pages, size, { zoom: drawn.current, scroll });
    if (!place) return;
    landed.current = scroll;
    if (following.current) following.current = { ...following.current, place };
    if (pendingScroll.current) apply(centredOn(pages, size, target.current, place), following.current);
  }, [scroller, pages, apply]);

  // Opening zoom, once per document (the viewer is keyed by document): a page
  // wider than the viewport opens at fit width, before the first paint. A
  // fresh scroller sits at 0,0 already, so there is no scroll to apply: a
  // pending one here would be consumed by the effect below in this same
  // commit and then never cleared, freezing the viewer at the top.
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const opening = initialZoom(pages, element.clientWidth);
    if (opening === target.current) return;
    target.current = opening;
    setView({ zoom: opening, scroll: null, fit: null });
    // Mount only, and safe as such because the viewer is keyed by document:
    // later resizes keep whatever zoom, or fit, the user chose.
  }, []);

  // The content has its new size once React commits: scroll then, before paint.
  useLayoutEffect(() => {
    const element = scroller.current;
    const scroll = pendingScroll.current;
    if (!element || !scroll) return;
    pendingScroll.current = null;
    element.scrollLeft = scroll.x;
    element.scrollTop = scroll.y;
    landed.current = { x: element.scrollLeft, y: element.scrollTop };
    // Re-renders before paint, together with the scroll metrics re-read.
    setView((current) => (current === view ? { ...current, scroll: null } : current));
  }, [scroller, view]);

  useEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      // Not passive: this stops the browser zooming the whole page.
      event.preventDefault();
      const box = element.getBoundingClientRect();
      const pointer = {
        x: event.clientX - box.left - element.clientLeft,
        y: event.clientY - box.top - element.clientTop,
      };
      zoomTo(wheelZoom(target.current, event.deltaY, event.deltaMode), pointer);
    };
    element.addEventListener('wheel', wheel, { passive: false });
    return () => element.removeEventListener('wheel', wheel);
  }, [scroller, zoomTo]);

  return { zoom, fit, pendingScroll: view.scroll, zoomTo, stepIn, stepOut, fitTo, refit, jumped };
}

/**
 * Keeps the fit that is on (`refit`) as the viewport, its scroll (`metrics`,
 * from `useScrollMetrics`) or the pages change. They only say when: `refit`
 * reads the scroller itself, so all it reads is of one moment.
 */
export function useKeepFit(refit: () => void, metrics: ScrollMetrics, pages: readonly PageSize[]): void {
  useLayoutEffect(refit, [refit, metrics, pages]);
}

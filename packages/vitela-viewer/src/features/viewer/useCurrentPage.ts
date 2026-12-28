// The page the reader is on: the one in the middle of the viewport, except
// that a page just gone to is it until the pages scroll or are laid out anew.
// With several short pages in view, or at either end of the document, the page
// asked for cannot always reach the middle.

import { useCallback, useLayoutEffect, useState, type RefObject } from 'react';
import { pageAt, type Layout } from './layout';

interface Arrival {
  readonly pageIndex: number;
  readonly top: number;
  readonly layout: Layout;
}

/** `top` and `height`: the scroll and the size of the viewport. */
export function useCurrentPage(scroller: RefObject<HTMLElement | null>, layout: Layout, top: number, height: number) {
  const [arrival, setArrival] = useState<Arrival | null>(null);
  const stays = arrival !== null && arrival.layout === layout && Math.abs(arrival.top - top) < 1;
  const index = stays ? arrival.pageIndex : (pageAt(layout, top + height / 2) ?? 0);
  // Gone once the scroll leaves it, or coming back would find it. Read from
  // the scroller: just arrived, `top` is still the one from before.
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!arrival || !element) return;
    if (arrival.layout !== layout || Math.abs(element.scrollTop - arrival.top) >= 1) setArrival(null);
  }, [scroller, arrival, layout, top]);
  /** Call it once the scroller shows `pageIndex`. */
  const arrived = useCallback(
    (pageIndex: number) => {
      const element = scroller.current;
      if (element) setArrival({ pageIndex, top: element.scrollTop, layout });
    },
    [scroller, layout],
  );
  return { current: index + 1, arrived };
}

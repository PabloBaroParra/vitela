import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { PageSize } from '@vitela/core';
import { anchorAt, layoutPages } from './layout';
import { useScrollMetrics } from './useScrollMetrics';
import { useKeepFit, useViewerZoom } from './useViewerZoom';
import { MAX_ZOOM, centredOn, fitZoom, zoomAround, type Size } from './zoom';

const pages: PageSize[] = Array(10).fill({ widthPt: 612, heightPt: 792, rotationDegrees: 0 });
const viewport = { width: 800, height: 600 };
const centre = { x: viewport.width / 2, y: viewport.height / 2 };

/** A scroller with a fixed viewport whose scroll offsets tests can set. */
function scroller(): HTMLDivElement {
  const element = document.createElement('div');
  Object.defineProperties(element, {
    clientWidth: { value: viewport.width },
    clientHeight: { value: viewport.height },
    scrollTop: { value: 0, writable: true },
    scrollLeft: { value: 0, writable: true },
  });
  return element;
}

/**
 * The hook in a scroller that behaves as a browser's: it can be resized, its
 * scroll never goes past its content, and each scrollbar takes `bar` px while
 * the content is longer than the viewport that way.
 */
function setup({ width, height }: Size = viewport, shown: readonly PageSize[] = pages, bar = 0) {
  const size = { width, height };
  const scroll = { top: 0, left: 0 };
  /** What the last render drew: as the viewer, across the width it knew of then. */
  let drawn = { pages: shown, zoom: 1, width };
  const content = () => layoutPages(drawn.pages, drawn.zoom, drawn.width);
  const client = (): Size => {
    if (size.height === 0) return { width: 0, height: 0 };
    const { width, height } = content();
    let down = height > size.height;
    const across = width > size.width - (down ? bar : 0);
    down ||= across && height > size.height - bar;
    return { width: size.width - (down ? bar : 0), height: size.height - (across ? bar : 0) };
  };
  // Clamped for good, as a browser does when it lays the content out.
  const settle = () => {
    // Hidden: it reads 0 and has its place back when it is shown.
    if (size.height === 0) return { top: 0, left: 0 };
    scroll.top = Math.max(0, Math.min(scroll.top, content().height - client().height));
    scroll.left = Math.max(0, Math.min(scroll.left, content().width - client().width));
    return scroll;
  };
  const element = document.createElement('div');
  Object.defineProperties(element, {
    clientWidth: { get: () => client().width },
    clientHeight: { get: () => client().height },
    offsetWidth: { get: () => size.width },
    offsetHeight: { get: () => size.height },
    scrollTop: { get: () => settle().top, set: (top: number) => (scroll.top = top) },
    scrollLeft: { get: () => settle().left, set: (left: number) => (scroll.left = left) },
  });
  const ref = { current: element };
  let renders = 0;
  const hook = renderHook(
    ({ shown }) => {
      if (++renders > 200) throw new Error('never settles');
      const view = useViewerZoom(ref, shown);
      const metrics = useScrollMetrics(ref);
      drawn = { pages: shown, zoom: view.zoom, width: metrics.width || size.width };
      settle();
      useKeepFit(view.refit, metrics, shown);
      return view;
    },
    { initialProps: { shown } },
  );
  const show = (next: readonly PageSize[]) => hook.rerender({ shown: next });
  const resize = (width: number, height: number) => {
    Object.assign(size, { width, height });
    show(drawn.pages);
  };
  /** The user scrolls: down to `top`. */
  const scrollTo = (top: number) => {
    element.scrollTop = top;
    show(drawn.pages);
  };
  /** The page in the middle of the view, and how far down it that is. */
  const middle = () => anchorAt(content(), { x: 0, y: element.scrollTop + element.clientHeight / 2 })!;
  /** The scrollTop with that place in the middle, as near as the content lets it. */
  const topOf = ({ page, y }: { readonly page: number; readonly y: number }) => {
    const slot = content().slots[page]!;
    const wanted = slot.top + y * slot.height - element.clientHeight / 2;
    return Math.max(0, Math.min(wanted, content().height - element.clientHeight));
  };
  /** The editor scrolls to `top` itself, in a commit where the scroller may already have another size. */
  const jump = (top: number, resized: Partial<Size> = {}) => {
    Object.assign(size, resized);
    element.scrollTop = top;
    hook.result.current.jumped();
  };
  return { element, size, client, jump, resize, show, scrollTo, middle, topOf, result: hook.result };
}

describe('useViewerZoom: fit modes', () => {
  it('fits a page and shows it whole', () => {
    const { element, result } = setup();
    act(() => result.current.fitTo('page', 1));
    expect(result.current.fit).toBe('page');
    expect(result.current.zoom).toBe(fitZoom('page', pages, viewport));
    expect(element.scrollTop).toBeCloseTo(centredOn(pages, viewport, result.current.zoom, { page: 1, x: 0.5, y: 0.5 }).scroll.y, 6);
  });

  it.each(['page', 'width'] as const)('keeps fit %s when the viewport changes size', (fit) => {
    const { resize, result } = setup();
    act(() => result.current.fitTo(fit, 0));
    resize(500, 400);
    expect(result.current.zoom).toBe(fitZoom(fit, pages, { width: 500, height: 400 }));
    resize(900, 700);
    expect(result.current.zoom).toBe(fitZoom(fit, pages, { width: 900, height: 700 }));
    expect(result.current.fit).toBe(fit);
  });

  it('lets the fit go on any other zoom, and then keeps that zoom', () => {
    const { resize, result } = setup();
    act(() => result.current.fitTo('width', 0));
    act(() => result.current.stepIn());
    const { zoom } = result.current;
    expect(result.current.fit).toBeNull();
    resize(500, 400);
    expect(result.current.zoom).toBe(zoom);
  });

  it('steps on from the zoom asked for last, before it is drawn', () => {
    const { result } = setup();
    act(() => {
      result.current.stepIn();
      result.current.stepIn();
    });
    // It opened at the width, under 100%.
    expect(result.current.zoom).toBe(1.1);
    act(() => result.current.stepOut());
    expect(result.current.zoom).toBe(1);
  });

  it.each([1, 5, 9])('keeps page index %i whole as the viewport grows, though the browser clamps the scroll first', (index) => {
    const { resize, middle, result } = setup({ width: 1000, height: 400 });
    act(() => result.current.fitTo('page', index));
    for (const height of [700, 900, 500, 1200]) {
      resize(1600, height);
      expect(result.current.zoom).toBe(fitZoom('page', pages, { width: 1600, height }));
      expect(middle().page).toBe(index);
      expect(middle().y).toBeCloseTo(0.5, 6);
    }
  });

  const cases = [0, 15].flatMap((bar) =>
    [0.5, 1, 2, 4].flatMap((from) =>
      (['page', 'width'] as const).flatMap((fit) => [0, 4, 9].map((index) => ({ bar, from, fit, index }))),
    ),
  );
  it.each(cases)('from $from to fit $fit on page index $index with $bar px scrollbars: the zoom and the place are right, and stay so', ({ bar, from, fit, index }) => {
    const { element, client, resize, scrollTo, middle, topOf, result } = setup({ width: 1000, height: 600 }, pages, bar);
    act(() => result.current.zoomTo(from));
    scrollTo(topOf({ page: index, y: 0.5 }));
    // Fit width keeps what is in the middle there; Fit page brings the page to it.
    const place = fit === 'page' ? { page: index, y: 0.5 } : middle();
    act(() => result.current.fitTo(fit, index));
    const check = () => {
      expect(result.current.zoom).toBeCloseTo(fitZoom(fit, pages, client()), 9);
      expect(element.scrollTop).toBeCloseTo(topOf(place), 6);
      expect(element.scrollLeft).toBe(0);
    };
    check();
    for (const [width, height] of [[1400, 900], [700, 500], [1000, 600], [1600, 1200]] as const) {
      resize(width, height);
      check();
    }
  });

  it('shows page 3 of 10 whole from 200%, beside a classic scrollbar', () => {
    const { element, scrollTo, topOf, result } = setup({ width: 1000, height: 600 }, pages, 15);
    act(() => result.current.zoomTo(2));
    scrollTo(topOf({ page: 2, y: 0.5 }));
    act(() => result.current.fitTo('page', 2));
    // Two pages of 568 px and their gaps.
    expect(element.scrollTop).toBeCloseTo(2 * (568 + 16), 3);
  });

  it('follows the reader’s own scroll, and not the one a new size brings', () => {
    const { resize, scrollTo, middle, topOf, result } = setup({ width: 1000, height: 600 }, pages, 15);
    act(() => result.current.fitTo('page', 9));
    scrollTo(topOf({ page: 3, y: 0.2 }));
    resize(1000, 900);
    expect(middle().page).toBe(3);
    expect(middle().y).toBeCloseTo(0.2, 6);
  });

  it.each([
    ['page', { height: 564 }],
    ['width', { width: 900 }],
  ] as const)('at fit %s keeps a jump of the editor’s made as the viewport changes size', (fit, resized) => {
    const { jump, scrollTo, show, middle, topOf, result } = setup({ width: 1000, height: 600 }, pages, 15);
    act(() => result.current.fitTo(fit, 2));
    scrollTo(topOf({ page: 2, y: 0.5 }));
    act(() => jump(topOf({ page: 8, y: 0.3 }), resized));
    const place = middle();
    expect(place.page).toBe(8);
    show(pages);
    expect(middle().page).toBe(8);
    expect(middle().y).toBeCloseTo(place.y, 6);
  });

  it('keeps a jump of the editor’s made while a zoom is still to be drawn', () => {
    const { jump, middle, topOf, result } = setup({ width: 1000, height: 600 }, pages, 15);
    for (const zoom of [() => result.current.fitTo('page', 2), () => result.current.zoomTo(2)]) {
      act(() => {
        zoom();
        jump(topOf({ page: 8, y: 0.3 }));
      });
      expect(middle().page).toBe(8);
      expect(middle().y).toBeCloseTo(0.3, 1);
      act(() => result.current.zoomTo(1));
    }
  });

  it('leaves the scroll alone when an edit changes neither the size nor the zoom', () => {
    const { element, show, topOf, result } = setup({ width: 1000, height: 600 }, pages, 15);
    act(() => result.current.fitTo('page', 2));
    // In the edit's own commit, by whoever: not seen as a scroll yet.
    const top = topOf({ page: 6, y: 0.4 });
    element.scrollTop = top;
    show([...pages]);
    expect(element.scrollTop).toBe(top);
  });

  it.each([2, 3])('uses the whole height for %i pages that had no scrollbar yet', (count) => {
    const { element, size, result } = setup({ width: 990, height: 600 }, pages.slice(0, count), 15);
    act(() => result.current.zoomTo(0.25));
    act(() => {
      // Measured in the fit's own commit: a horizontal scrollbar shows for it,
      // as the content is still as wide as the view without the vertical one.
      size.width = 1000;
      element.dispatchEvent(new Event('scroll'));
      result.current.fitTo('page', 1);
    });
    expect(result.current.zoom).toBeCloseTo(fitZoom('page', pages, { width: 985, height: 600 }), 9);
  });

  it('does not move the pages at fit width when only the height changes', () => {
    const { element, resize, result } = setup({ width: 1000, height: 600 });
    act(() => result.current.fitTo('width', 0));
    element.scrollTop = 0;
    resize(1000, 700);
    resize(1000, 400);
    expect(element.scrollTop).toBe(0);
  });

  it('fits again when it is shown after being hidden, at another size or with other pages', () => {
    const { resize, show, middle, result } = setup();
    act(() => result.current.fitTo('page', 4));
    resize(0, 0);
    resize(900, 700);
    expect(result.current.zoom).toBe(fitZoom('page', pages, { width: 900, height: 700 }));
    expect(middle().page).toBe(4);
    resize(0, 0);
    const turned: PageSize[] = pages.map(() => ({ widthPt: 792, heightPt: 612, rotationDegrees: 90 }));
    show(turned);
    resize(900, 700);
    expect(result.current.zoom).toBe(fitZoom('page', turned, { width: 900, height: 700 }));
    expect(middle().page).toBe(4);
    expect(middle().y).toBeCloseTo(0.5, 6);
  });

  describe('with a scrollbar that comes and goes with the fit', () => {
    const one = pages.slice(0, 1);
    const wide = (width: number, shown = one) => fitZoom('width', shown, { width, height: 0 });

    it.each([false, true])('settles beside it, though the narrower fit would not need it (scrollbar showing: %s)', (showing) => {
      // 1026 px tall across the whole width, 1007 px beside the scrollbar.
      const { result } = setup({ width: 800, height: 1015 }, one, 15);
      act(() => result.current.zoomTo(showing ? 1.5 : 0.5));
      act(() => result.current.fitTo('width', 0));
      expect(result.current.zoom).toBe(wide(785));
      expect(result.current.fit).toBe('width');
    });

    it('makes up for it after a resize, and after a change of the pages', () => {
      const { result, resize, show } = setup({ width: 800, height: 2000 }, one, 15);
      act(() => result.current.fitTo('width', 0));
      expect(result.current.zoom).toBe(wide(800));
      resize(1200, 1100);
      expect(result.current.zoom).toBe(wide(1185));
      // Turned, it is short enough to do without.
      const turned: PageSize[] = [{ widthPt: 792, heightPt: 612, rotationDegrees: 90 }];
      show(turned);
      expect(result.current.zoom).toBe(wide(1200, turned));
    });
  });
});

describe('useViewerZoom', () => {
  it('anchors the next zoom on the current scroll after a zoom that changed nothing', () => {
    const element = scroller();
    const { result } = renderHook(() => useViewerZoom({ current: element }, pages));

    // Fit width twice, or Ctrl+wheel at a limit: the zoom does not change.
    act(() => result.current.zoomTo(1));
    // The user scrolls down, then zooms.
    element.scrollTop = 3000;
    element.scrollLeft = 20;
    act(() => result.current.zoomTo(2));

    const expected = zoomAround(pages, viewport, { zoom: 1, scroll: { x: 20, y: 3000 } }, 2, centre).scroll;
    expect(result.current.zoom).toBe(2);
    expect({ x: element.scrollLeft, y: element.scrollTop }).toEqual(expected);
  });

  it('anchors on the current scroll after a wheel zoom past the maximum', () => {
    const element = scroller();
    const { result } = renderHook(() => useViewerZoom({ current: element }, pages));
    act(() => result.current.zoomTo(MAX_ZOOM));
    act(() => result.current.zoomTo(MAX_ZOOM * 2));
    element.scrollTop = 9000;
    element.scrollLeft = 0;
    act(() => result.current.zoomTo(2));

    const expected = zoomAround(pages, viewport, { zoom: MAX_ZOOM, scroll: { x: 0, y: 9000 } }, 2, centre).scroll;
    expect({ x: element.scrollLeft, y: element.scrollTop }).toEqual(expected);
  });
});

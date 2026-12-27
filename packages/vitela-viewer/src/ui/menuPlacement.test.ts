import { describe, expect, it, vi } from 'vitest';
import { MENU_MARGIN, placeMenu, visibleViewport, type Anchor } from './menuPlacement';

const viewport: Anchor = { left: 0, top: 0, width: 800, height: 600 };
const size = { width: 160, height: 150 };
const point = (left: number, top: number): Anchor => ({ left, top, width: 0, height: 0 });

describe('placeMenu', () => {
  it('goes down and right from the pointer', () => {
    expect(placeMenu(point(100, 200), size, viewport)).toEqual({ x: 100, y: 200 });
  });

  it('flips to the other side of the pointer where it has no room', () => {
    expect(placeMenu(point(780, 200), size, viewport)).toEqual({ x: 620, y: 200 });
    expect(placeMenu(point(100, 590), size, viewport)).toEqual({ x: 100, y: 440 });
  });

  it('goes under a line of text, or over it at the foot of the viewport', () => {
    expect(placeMenu({ left: 100, top: 200, width: 300, height: 20 }, size, viewport)).toEqual({ x: 100, y: 220 });
    expect(placeMenu({ left: 100, top: 560, width: 300, height: 20 }, size, viewport)).toEqual({ x: 100, y: 410 });
  });

  it('stays whole inside a narrow viewport, wherever it is opened', () => {
    const narrow = { left: 0, top: 0, width: 360, height: 640 };
    const wide = { width: 250, height: 170 };
    for (const x of [0, 5, 180, 355, 360]) {
      for (const y of [0, 320, 640]) {
        const at = placeMenu(point(x, y), wide, narrow);
        expect(at.x).toBeGreaterThanOrEqual(MENU_MARGIN);
        expect(at.y).toBeGreaterThanOrEqual(MENU_MARGIN);
        expect(at.x + wide.width).toBeLessThanOrEqual(360 - MENU_MARGIN);
        expect(at.y + wide.height).toBeLessThanOrEqual(640 - MENU_MARGIN);
      }
    }
  });

  it('starts at the near edge of a viewport it does not fit in, and follows a zoomed-in one', () => {
    expect(placeMenu(point(50, 50), size, { left: 0, top: 0, width: 100, height: 100 })).toEqual({ x: MENU_MARGIN, y: MENU_MARGIN });
    expect(placeMenu(point(300, 300), size, { left: 290, top: 290, width: 400, height: 300 })).toEqual({ x: 300, y: 300 });
    expect(placeMenu(point(291, 291), size, { left: 290, top: 290, width: 400, height: 300 })).toEqual({ x: 298, y: 298 });
  });
});

describe('visibleViewport', () => {
  it('is what the pinch zoom shows, or the window without one', () => {
    vi.stubGlobal('visualViewport', { offsetLeft: 10, offsetTop: 20, width: 200, height: 300 });
    expect(visibleViewport()).toEqual({ left: 10, top: 20, width: 200, height: 300 });
    vi.stubGlobal('visualViewport', null);
    expect(visibleViewport()).toMatchObject({ left: 0, top: 0 });
  });
});

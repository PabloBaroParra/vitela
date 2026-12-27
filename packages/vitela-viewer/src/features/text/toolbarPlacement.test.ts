import { describe, expect, it } from 'vitest';
import type { Rect } from '../viewer/layout';
import { inView, placeToolbar, TOOLBAR_GAP, VIEW_MARGIN } from './toolbarPlacement';

const SIZE = { width: 300, height: 40 };
const view: Rect = { left: 0, top: 1000, width: 800, height: 600 };
const line = (left: number, top: number, width = 100, height = 20): Rect => ({ left, top, width, height });

/** Whether the toolbar put at `at` covers any of `lines`. */
const covers = (at: { x: number; y: number }, lines: readonly Rect[], size = SIZE) =>
  lines.some((r) => at.x < r.left + r.width && r.left < at.x + size.width && at.y < r.top + r.height && r.top < at.y + size.height);

describe('placeToolbar', () => {
  it('sits above the first line, centred on it', () => {
    const lines = [line(400, 1200, 200), line(100, 1230, 500)];
    expect(placeToolbar(lines, view, SIZE)).toEqual({ x: 350, y: 1200 - TOOLBAR_GAP - SIZE.height });
  });

  it('goes below the last line when there is no room above', () => {
    const lines = [line(400, 1010, 200), line(100, 1040, 500)];
    expect(placeToolbar(lines, view, SIZE)).toEqual({ x: 200, y: 1060 + TOOLBAR_GAP });
  });

  it('finds the last line of a real page, whose measures do not add up exactly', () => {
    // As the core gives them, in points, on a page 16 px down at 110%.
    const tops = [65.37645721435547, 83.6262435913086, 101.87602996826172, 120.12581634521484, 138.3756103515625];
    const heights = [15.29452896118164, 15.379448890686035, 14.620630264282227, 15.33332347869873, 15.308506965637207];
    const lines = tops.map((top, index) => {
      const [css, size] = [top * (96 / 72) * 1.1, heights[index]! * (96 / 72) * 1.1];
      return line(100, 16 + css, 200, size);
    });
    const last = lines.at(-1)!;
    const at = placeToolbar(lines, { ...view, top: 80 }, SIZE);
    expect(at.y).toBeCloseTo(last.top + last.height + TOOLBAR_GAP);
  });

  it('goes below when the first line is scrolled out above', () => {
    const lines = [line(100, 900), line(100, 1100)];
    expect(placeToolbar(lines, view, SIZE).y).toBe(1120 + TOOLBAR_GAP);
  });

  it('stays inside the view at both sides, also when it is scrolled sideways', () => {
    expect(placeToolbar([line(5, 1200, 10)], view, SIZE).x).toBe(VIEW_MARGIN);
    expect(placeToolbar([line(780, 1200, 10)], view, SIZE).x).toBe(800 - VIEW_MARGIN - SIZE.width);
    expect(placeToolbar([line(5, 1200, 10)], { ...view, left: 250 }, SIZE).x).toBe(250 + VIEW_MARGIN);
  });

  it('goes beside a selection taller than the view, at whichever side has room', () => {
    const left = [line(50, 900, 300, 900)];
    const right = [line(450, 900, 300, 900)];
    expect(placeToolbar(left, view, SIZE).x).toBe(350 + TOOLBAR_GAP);
    expect(placeToolbar(right, view, SIZE).x).toBe(450 - TOOLBAR_GAP - SIZE.width);
    for (const lines of [left, right]) {
      const at = placeToolbar(lines, view, SIZE);
      expect(covers(at, lines)).toBe(false);
      expect(at.y).toBe(view.top + VIEW_MARGIN);
    }
  });

  it('covers a selection that fills the view, but stays inside it', () => {
    const at = placeToolbar([line(0, 900, 800, 900)], view, SIZE);
    expect(at.y).toBe(view.top + VIEW_MARGIN);
    expect(at.x).toBeGreaterThanOrEqual(view.left + VIEW_MARGIN);
    expect(at.x + SIZE.width).toBeLessThanOrEqual(view.left + view.width - VIEW_MARGIN);
  });

  it('starts at the near edge of a view too narrow for it', () => {
    expect(placeToolbar([line(100, 1200)], { ...view, width: 200 }, SIZE).x).toBe(VIEW_MARGIN);
  });

  it('finds the first and last lines whatever their order (a turned page)', () => {
    const lines = [line(300, 1300, 20, 100), line(270, 1200, 20, 250)];
    expect(placeToolbar(lines, view, SIZE).y).toBe(1200 - TOOLBAR_GAP - SIZE.height);
  });
});

describe('inView', () => {
  it('is whether any of the selection shows', () => {
    expect(inView([line(100, 1200)], view)).toBe(true);
    expect(inView([line(100, 900), line(100, 1100)], view)).toBe(true);
    expect(inView([line(100, 900)], view)).toBe(false);
    expect(inView([line(100, 1700)], view)).toBe(false);
    expect(inView([line(900, 1200)], view)).toBe(false);
    expect(inView([], view)).toBe(false);
    // Not laid out yet, or a hidden tab.
    expect(inView([line(100, 0)], { left: 0, top: 0, width: 0, height: 0 })).toBe(false);
  });
});

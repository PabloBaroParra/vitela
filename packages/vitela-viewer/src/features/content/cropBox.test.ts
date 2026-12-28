import { describe, expect, it } from 'vitest';
import type { PagePoint } from '@vitela/core';
import { cropHandles, dragged, fits, NOTHING_HIDDEN, parseLength, sameLengths, shownLength, shownPart, type CropHandle, type Quad } from './cropBox';

const p = (x: number, y: number): PagePoint => ({ x, y });
/** 200 by 100 points, upright. */
const upright: Quad = [p(100, 50), p(300, 50), p(300, 150), p(100, 150)];
/** The same, turned a quarter clockwise about its top left: its top runs down the page. */
const turned: Quad = [p(100, 50), p(100, 250), p(0, 250), p(0, 50)];
const LEAST = 0.01;
const hidden = (left: number, top: number, right: number, bottom: number) => ({ left, top, right, bottom });

describe('the part of a cropped image in sight', () => {
  it('is measured along the image, not the page', () => {
    expect(shownPart(upright, hidden(20, 10, 40, 5))).toEqual([p(120, 60), p(260, 60), p(260, 145), p(120, 145)]);
    expect(shownPart(turned, hidden(20, 10, 0, 0))).toEqual([p(90, 70), p(90, 250), p(0, 250), p(0, 70)]);
  });
});

describe('dragging a side or a corner', () => {
  it('moves only its own sides, by how far the pointer went along the image', () => {
    const drag = (handle: CropHandle, dx: number, dy: number, from = NOTHING_HIDDEN) => dragged(upright, from, handle, dx, dy, LEAST);
    expect(drag('w', 30, 7)).toEqual(hidden(30, 0, 0, 0));
    expect(drag('n', 7, 12)).toEqual(hidden(0, 12, 0, 0));
    expect(drag('se', -30, -12)).toEqual(hidden(0, 0, 30, 12));
    expect(drag('ne', -30, 12, hidden(5, 5, 5, 5))).toEqual(hidden(5, 17, 35, 5));
    // The left of this one is up on the page.
    expect(dragged(turned, NOTHING_HIDDEN, 'w', 7, 30, LEAST)).toEqual(hidden(30, 0, 0, 0));
  });

  it('shows no more than there is and hides no more than may be hidden', () => {
    expect(dragged(upright, hidden(20, 0, 0, 0), 'w', -500, 0, LEAST)).toEqual(NOTHING_HIDDEN);
    const most = dragged(upright, hidden(0, 0, 50, 0), 'w', 500, 0, LEAST);
    expect(most.left).toBeCloseTo(148, 3);
    expect(fits(upright, most, LEAST)).toBe(true);
    // As good as none is none: the field would say 0.
    expect(dragged(upright, hidden(20, 0, 0, 0), 'w', -19.97, 0, LEAST).left).toBe(0);
  });
});

describe('what may be hidden', () => {
  it('leaves a part of each dimension in sight', () => {
    expect(fits(upright, hidden(100, 0, 98, 0), LEAST)).toBe(true);
    expect(fits(upright, hidden(100, 0, 98.1, 0), LEAST)).toBe(false);
    expect(fits(upright, hidden(0, 60, 0, 60), LEAST)).toBe(false);
  });

  it('is typed with either decimal sign and never below nothing', () => {
    expect(['12', ' 12.5 ', '12,5', '.5', '0'].map(parseLength)).toEqual([12, 12.5, 12.5, 0.5, 0]);
    expect(['', '-1', '1e3', 'big', '1,2,3', '1'.repeat(400)].map(parseLength)).toEqual([null, null, null, null, null, null]);
    expect([shownLength(12.345, 'en'), shownLength(12.345, 'es'), shownLength(0.04, 'en'), shownLength(1234, 'en')]).toEqual(['12.3', '12,3', '0', '1234']);
  });

  it('is the same crop when the fields say the same', () => {
    expect(sameLengths(hidden(1.02, 0, 0, 0), hidden(1, 0, 0, 0))).toBe(true);
    expect(sameLengths(hidden(1.2, 0, 0, 0), hidden(1, 0, 0, 0))).toBe(false);
  });
});

describe('where the handles are', () => {
  /** Whether no two targets of 44 px overlap. */
  const apart = (handles: ReturnType<typeof cropHandles>) =>
    handles.every((a, i) => handles.every((b, j) => i === j || Math.abs(a.x - b.x) >= 43.999 || Math.abs(a.y - b.y) >= 43.999));

  it('are eight around an image with room for them, on its edge', () => {
    const handles = cropHandles(upright, NOTHING_HIDDEN, 1);
    expect(handles.map(({ handle }) => handle)).toEqual(['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']);
    expect(handles[0]).toMatchObject({ x: 100, y: 50 });
    expect(handles[3]).toMatchObject({ x: 300, y: 100 });
  });

  it('never share a point under a finger, however small what is in sight', () => {
    for (const scale of [2, 1, 0.5, 0.3, 0.05]) expect(apart(cropHandles(upright, hidden(10, 5, 20, 5), scale))).toBe(true);
    expect(cropHandles(upright, NOTHING_HIDDEN, 0.3).map(({ handle }) => handle)).toEqual(['nw', 'n', 'ne', 'se', 's', 'sw']);
    expect(cropHandles(upright, NOTHING_HIDDEN, 0.05)).toHaveLength(4);
  });

  it('go with the image as it is seen: the dot stays on its edge', () => {
    const [nw, n] = cropHandles(turned, NOTHING_HIDDEN, 0.5);
    expect(nw).toMatchObject({ dot: p(50, 25) });
    expect(n).toMatchObject({ dot: p(50, 75) });
    // Room is missing across the image (50 px): outwards there is to the sides of the page.
    expect(nw!.x).toBeGreaterThan(50);
  });
});

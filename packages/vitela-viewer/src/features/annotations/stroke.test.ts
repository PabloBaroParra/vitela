import { describe, expect, it } from 'vitest';
import { DEFAULT_STROKE, dashArray, inkExtent, OPACITY_PRESETS, strokedBox, WIDTH_PRESETS, withPreset } from './stroke';

const box = { left: 100, top: 200, width: 80, height: 40 };

describe('the stroke presets', () => {
  it('are Linux’s, and hold the default', () => {
    expect(WIDTH_PRESETS).toEqual([1, 2, 3, 4, 6, 8, 12]);
    expect(OPACITY_PRESETS).toEqual([10, 25, 50, 75, 90, 100]);
    expect(DEFAULT_STROKE).toEqual({ widthPt: 1, opacityPercent: 100, dash: 'solid' });
  });

  it('make room, in order, for a value that is none of them', () => {
    expect(withPreset(WIDTH_PRESETS, 4)).toEqual(WIDTH_PRESETS);
    expect(withPreset(WIDTH_PRESETS, 5)).toEqual([1, 2, 3, 4, 5, 6, 8, 12]);
    expect(withPreset(OPACITY_PRESETS, 33)).toEqual([10, 25, 33, 50, 75, 90, 100]);
  });
});

describe('dashArray', () => {
  it('grows with the width, as the core saves it, and is none for a solid line', () => {
    expect(dashArray({ ...DEFAULT_STROKE, widthPt: 4, dash: 'dashed' })).toBe('12 12');
    expect(dashArray({ ...DEFAULT_STROKE, widthPt: 2, dash: 'dotted' })).toBe('2 4');
    expect(dashArray(DEFAULT_STROKE)).toBeUndefined();
  });
});

describe('strokedBox', () => {
  it('keeps the whole line inside the box, as the saved file paints it', () => {
    expect(strokedBox(box, 4)).toEqual({ x: 102, y: 202, width: 76, height: 36, strokeWidth: 4 });
  });

  it('keeps the whole width, which its dashes go by, in a box under two widths across', () => {
    expect(strokedBox({ ...box, height: 16 }, 12)).toEqual({ x: 106, y: 206, width: 68, height: 4, strokeWidth: 12 });
  });

  it('covers a box under one width across, without leaving it or vanishing', () => {
    // An SVG rectangle with a side of 0 is not drawn at all.
    expect(strokedBox({ ...box, height: 8 }, 12)).toEqual({ x: 104, y: 204, width: 72, height: 0.01, strokeWidth: 8 });
  });
});

describe('inkExtent', () => {
  const zigzag = [
    { x: 100, y: 200 },
    { x: 110, y: 150 },
    { x: 120, y: 200 },
  ];

  it('goes a width past the points, where the saved file cuts the corners', () => {
    expect(inkExtent(zigzag, 12)).toEqual({ x: 88, y: 138, width: 44, height: 74 });
  });

  it('goes half a width past them for the default line', () => {
    expect(inkExtent(zigzag, 1)).toEqual({ x: 99.5, y: 149.5, width: 21, height: 51 });
  });
});

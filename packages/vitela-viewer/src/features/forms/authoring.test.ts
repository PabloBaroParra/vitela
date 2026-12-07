import { describe, expect, it } from 'vitest';
import type { PageSize } from '@vitela/core';
import { viewerCatalogs } from '../../i18n/catalog';
import { createTranslator } from '../../i18n/translate';
import { FIELD_KINDS, movedRect, parseSize, placedRect, resizedRect } from './authoring';

const upright: PageSize = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };
const turned: PageSize = { widthPt: 792, heightPt: 612, rotationDegrees: 90 };

describe('placedRect', () => {
  it("puts the kind's box with its top-left corner at the click, sized as the native shells do", () => {
    const t = createTranslator(viewerCatalogs, 'en');
    expect(FIELD_KINDS.map(({ kind, label }) => [kind, t(label)])).toEqual([
      ['text', 'Text field'],
      ['checkbox', 'Checkbox'],
      ['radio', 'Radio group'],
      ['dropdown', 'Dropdown'],
    ]);
    expect(placedRect('text', { x: 72, y: 100 }, upright)).toEqual({ left: 72, top: 100, width: 144, height: 36 });
    expect(placedRect('checkbox', { x: 72, y: 100 }, upright)).toEqual({ left: 72, top: 100, width: 18, height: 18 });
    expect(placedRect('radio', { x: 72, y: 100 }, upright)).toEqual({ left: 72, top: 100, width: 144, height: 48 });
    expect(placedRect('dropdown', { x: 72, y: 100 }, upright)).toEqual({ left: 72, top: 100, width: 144, height: 36 });
  });

  it('slides the box back onto the page near an edge', () => {
    expect(placedRect('text', { x: 600, y: 780 }, upright)).toEqual({ left: 468, top: 756, width: 144, height: 36 });
  });

  it("turns the box with a quarter-turned page, so the field's text runs with the page's", () => {
    expect(placedRect('text', { x: 100, y: 50 }, turned)).toEqual({ left: 100, top: 50, width: 36, height: 144 });
    expect(placedRect('text', { x: 100, y: 50 }, { ...upright, rotationDegrees: 180 })).toEqual({
      left: 100,
      top: 50,
      width: 144,
      height: 36,
    });
  });
});

describe('movedRect and resizedRect', () => {
  const rect = { left: 72, top: 100, width: 144, height: 36 };

  it('moves the box so its top-left corner is at the click, its size kept, on the page', () => {
    expect(movedRect(rect, { x: 300, y: 400 }, upright)).toEqual({ left: 300, top: 400, width: 144, height: 36 });
    expect(movedRect(rect, { x: 600, y: 790 }, upright)).toEqual({ left: 468, top: 756, width: 144, height: 36 });
  });

  it('keeps the top-left corner when resizing, sliding back only past the page edge', () => {
    expect(resizedRect(rect, { width: 200, height: 50 }, upright)).toEqual({ left: 72, top: 100, width: 200, height: 50 });
    expect(resizedRect(rect, { width: 600, height: 50 }, upright)).toEqual({ left: 12, top: 100, width: 600, height: 50 });
  });
});

describe('parseSize', () => {
  it('reads finite, positive widths and heights in points', () => {
    expect(parseSize('200', '50.5')).toEqual({ width: 200, height: 50.5 });
  });

  it.each([
    ['0', '10'],
    ['-5', '10'],
    ['abc', '10'],
    ['10', ''],
    ['Infinity', '10'],
  ])('refuses %s x %s', (width, height) => {
    expect(parseSize(width, height)).toBeNull();
  });
});

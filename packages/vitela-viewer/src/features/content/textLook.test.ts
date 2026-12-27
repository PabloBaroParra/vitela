import { describe, expect, it } from 'vitest';
import type { Rgb, TextRunOffer } from '@vitela/core';
import { answeredItems } from './selection';
import { hexOf, lookOf, parseSize, rgbOf, sameLook, stepSize } from './textLook';

const RED: Rgb = { r: 220, g: 40, b: 40 };
const run = (more: Partial<TextRunOffer> = {}): TextRunOffer => ({ sizePt: 12, color: RED, sizeRefusal: null, colorRefusal: null, ...more });

describe('how several runs look as one', () => {
  it('is what they share, rounded as it is shown', () => {
    expect(lookOf([run({ sizePt: 11.9999 }), run()])).toEqual({ size: 12, color: RED, sizeRefusal: null, colorRefusal: null });
    expect(lookOf([run({ sizePt: 10.126 })])?.size).toBe(10.13);
    expect(lookOf([])).toBeNull();
  });

  it('is mixed where they differ, and unknown for a colour none can tell', () => {
    expect(lookOf([run(), run({ sizePt: 14, color: { r: 0, g: 0, b: 0 } })])).toMatchObject({ size: 'mixed', color: 'mixed' });
    expect(lookOf([run({ color: null }), run({ color: null })])?.color).toBe('unknown');
    expect(lookOf([run({ color: null }), run()])?.color).toBe('mixed');
  });

  it('refuses what any of them refuses, with the first reason', () => {
    expect(lookOf([run(), run({ sizeRefusal: 'noSize' }), run({ sizeRefusal: 'clips', colorRefusal: 'clips' })])).toMatchObject({
      sizeRefusal: 'noSize',
      colorRefusal: 'clips',
    });
  });
});

describe('a typed size', () => {
  it.each([
    ['18', 18],
    [' 10,5 ', 10.5],
    ['10.5 pt', 10.5],
    ['12PT', 12],
    ['.5', null],
    ['1', 1],
    ['1000', 1000],
    ['1000.01', null],
    ['10.126', 10.13],
    ['0', null],
    ['-4', null],
    ['1e2', null],
    ['big', null],
    ['', null],
  ])('reads %j as %j', (text, size) => expect(parseSize(text)).toBe(size));

  it('goes up and down a point at a time, never out of range', () => {
    expect(stepSize(12, 1)).toBe(13);
    expect(stepSize(10.13, -1)).toBe(9.13);
    expect(stepSize(1.4, -1)).toBe(1);
    expect(stepSize(1000, 1)).toBe(1000);
  });
});

it('writes a colour as a picker does, and reads it back', () => {
  expect(hexOf({ r: 220, g: 4, b: 255 })).toBe('#dc04ff');
  expect(rgbOf('#dc04ff')).toEqual({ r: 220, g: 4, b: 255 });
  expect(rgbOf('red')).toBeNull();
});

it('tells a value already there from a new one', () => {
  const look = lookOf([run()])!;
  expect(sameLook(look, { sizePt: 12 })).toBe(true);
  expect(sameLook(look, { sizePt: 12, color: { r: 0, g: 0, b: 0 } })).toBe(false);
  expect(sameLook({ ...look, color: 'mixed' }, { color: RED })).toBe(false);
});

describe('the members a change answered', () => {
  const at = { pageIndex: 0, rect: { left: 0, top: 0, width: 1, height: 1 }, pending: false };
  const text = { kind: 'run', id: 4, ...at, fontName: 'F1', fontKind: 'standard14', text: 'a', editable: true } as const;
  const image = { kind: 'image', id: 4, ...at, inline: false } as const;
  const content = { runs: [text], images: [image], paths: [] };
  const members = { runIds: [4], imageIds: [4], pathIds: [] };

  it('are found by their ids in the read they are for, all of them or none', () => {
    expect(answeredItems(content, 'k', { key: 'k', members })).toEqual([text, image]);
    expect(answeredItems(content, 'other', { key: 'k', members })).toEqual([]);
    expect(answeredItems(content, 'k', { key: 'k', members: { ...members, pathIds: [1] } })).toEqual([]);
    expect(answeredItems(content, 'k', null)).toEqual([]);
  });
});

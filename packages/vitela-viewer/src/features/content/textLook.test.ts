import { describe, expect, it } from 'vitest';
import type { ParagraphOffer, Rgb, TextRunOffer } from '@vitela/core';
import { answeredItems } from './selection';
import { hexOf, rgbOf } from '../annotations/geometry';
import { changedLook, FIELD_ORDER, LOOK_FIELDS, lookAfter, lookOf, parseSize, sameLook, stepSize } from './textLook';

const RED: Rgb = { r: 220, g: 40, b: 40 };
const run = (more: Partial<TextRunOffer> = {}): TextRunOffer => ({ sizePt: 12, letterSpacingPt: 0, color: RED, sizeRefusal: null, colorRefusal: null, ...more });

describe('how several runs look as one', () => {
  it('is what they share, rounded as it is shown', () => {
    expect(lookOf([run({ sizePt: 11.9999 }), run()])).toEqual({ size: 12, leastSize: 11.9999, letters: 0, color: RED, sizeRefusal: null, colorRefusal: null, lines: null });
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

describe('a letter spacing', () => {
  const letters = LOOK_FIELDS.letters;

  it('is what the runs share, never less than nothing by a rounding, or mixed', () => {
    expect(lookOf([run({ letterSpacingPt: -0.0001 }), run()])?.letters).toBe(0);
    expect(lookOf([run({ letterSpacingPt: -0.126 })])?.letters).toBe(-0.13);
    expect(lookOf([run({ letterSpacingPt: 1 }), run()])?.letters).toBe('mixed');
    expect(letters.of(lookOf([run({ letterSpacingPt: 1 }), run()])!)).toBeNull();
  });

  it.each([
    ['1,5 pt', 1.5],
    ['0', 0],
    ['-0.5', -0.5],
    ['−0,5', -0.5],
    ['-.5', -0.5],
    ['+2', 2],
    ['0.126', 0.13],
    ['-0.126', -0.13],
    ['-0.001', 0],
    ['', null],
    ['-', null],
    ['--1', null],
    ['1,2.3', null],
    ['wide', null],
  ])('typed as %j is read as %j', (text, points) => expect(letters.parse(text)).toBe(points));

  it('is no number past all of them', () => expect(letters.parse('9'.repeat(400))).toBeNull());

  it('steps by a tenth of a point, over nothing too, without noise', () => {
    const look = lookOf([run()]);
    const seen: number[] = [];
    for (let at = 0.3; at > -0.3; ) seen.push((at = letters.step(at, -1, look)));
    expect(seen).toEqual([0.2, 0.1, 0, -0.1, -0.2, -0.3]);
    seen.length = 0;
    for (let at = -0.2; at < 0.2; ) seen.push((at = letters.step(at, 1, look)));
    expect(seen).toEqual([-0.1, 0, 0.1, 0.2]);
    expect(letters.step(0.05, -1, look)).toBe(-0.05);
  });

  it('steps no further than the smallest of the texts takes, by its true size', () => {
    const look = lookOf([run({ sizePt: 20 }), run({ sizePt: 10.126 })]);
    // A fifth of 10.126, and all of it: rounded, both would be out of range.
    expect(letters.step(-2, -1, look)).toBe(-2.02);
    expect(letters.step(-2.02, -1, look)).toBe(-2.02);
    expect(letters.step(10.1, 1, look)).toBe(10.12);
    expect(letters.step(11.9, 1, lookOf([run()]))).toBe(12);
    expect(letters.step(-2.8, -1, lookOf([run({ sizePt: 14.4 })]))).toBe(-2.88);
    // Left too wide by a smaller size: closer is back in range, wider is nowhere.
    const small = changedLook(lookOf([run({ letterSpacingPt: 10 })])!, { sizePt: 5 });
    expect(letters.step(10, 1, small)).toBe(10);
    expect(letters.step(10, -1, small)).toBe(5);
  });

  it('is there already or not, and stays in another size', () => {
    const look = lookOf([run({ letterSpacingPt: 0.499 })])!;
    expect(sameLook(look, { letterSpacingPt: 0.5 })).toBe(true);
    expect(sameLook(look, { letterSpacingPt: 0 })).toBe(false);
    expect(sameLook({ ...look, letters: 'mixed' }, { letterSpacingPt: 0.5 })).toBe(false);
    expect(lookAfter(look, [{ letterSpacingPt: -1 }, { sizePt: 24 }])).toMatchObject({ size: 24, letters: -1 });
  });

  it('goes in after the size and before the line spacing', () => expect(FIELD_ORDER).toEqual(['size', 'letters', 'leading']));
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

describe('the lines of a paragraph', () => {
  const offer: ParagraphOffer = { alignedAs: ['left'], leadingPt: 14.399, evenlySpaced: true, refusal: null, spacingRefusal: null, justifyRefusal: null, edgeRefusal: null };
  const lines = (more: Partial<ParagraphOffer> = {}) => lookOf([run()], { ...offer, ...more })!;

  it('are held by the reason that holds all of them, else each by its own', () => {
    expect(lines().lines).toEqual({ alignedAs: ['left'], leading: 14.4, evenlySpaced: true, edgeRefusal: null, justifyRefusal: null, spacingRefusal: null });
    const each = { spacingRefusal: 'textBeside', justifyRefusal: 'gapsTooWide', edgeRefusal: 'wordsPutApart' } as const;
    expect(lines(each).lines).toMatchObject(each);
    expect(lines({ ...each, refusal: 'notLevel' }).lines).toMatchObject({ spacingRefusal: 'notLevel', justifyRefusal: 'notLevel', edgeRefusal: 'notLevel' });
  });

  it('are there already by what the core says, not by the one it calls them', () => {
    expect(sameLook(lines({ alignedAs: ['left', 'right'] }), { alignment: 'right' })).toBe(true);
    // Justified lines are at the left as well, but going there takes that back.
    expect(sameLook(lines({ alignedAs: ['justified'] }), { alignment: 'left' })).toBe(false);
    expect(sameLook(lines(), { leadingPt: 14.4 })).toBe(true);
    expect(sameLook(lines({ evenlySpaced: false }), { leadingPt: 14.4 })).toBe(false);
    expect(sameLook(lookOf([run()])!, { alignment: 'left' })).toBe(false);
  });

  it('have no spacing that is known once another size was asked for, until one is', () => {
    const larger = changedLook(lines(), { sizePt: 14 });
    expect(larger.lines).toMatchObject({ alignedAs: ['left'], leading: null });
    expect(sameLook(larger, { leadingPt: 14.4 })).toBe(false);
    expect(lookAfter(lines(), [{ sizePt: 14 }, { leadingPt: 20 }]).lines?.leading).toBe(20);
    expect(lookAfter(lines(), [{ leadingPt: 20 }, { sizePt: 14 }]).lines?.leading).toBeNull();
    expect(changedLook(lines({ evenlySpaced: false }), { leadingPt: 14.4, alignment: 'center' }).lines).toMatchObject({ alignedAs: ['center'], leading: 14.4, evenlySpaced: true });
  });

  it.each([
    ['14,4 pt', 14.4],
    ['7.126', 7.13],
    ['0.001', null],
    ['0', null],
    ['-14', null],
    ['', null],
    ['wide', null],
  ])('have a spacing typed as %j read as %j', (text, spacing) => expect(LOOK_FIELDS.leading.parse(text)).toBe(spacing));

  it('step by a point and stay more than nothing apart', () => {
    expect(LOOK_FIELDS.leading.step(14.4, -1, null)).toBe(13.4);
    expect(LOOK_FIELDS.leading.step(0.5, -1, null)).toBe(0.01);
  });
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

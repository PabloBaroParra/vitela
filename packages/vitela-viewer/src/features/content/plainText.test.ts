import { describe, expect, it } from 'vitest';
import type { ContentImage, ContentPath, ContentRun, PageRect } from '@vitela/core';
import { plainTextOf } from './plainText';

let nextId = 1;
const run = (text: string, rect: PageRect): ContentRun => ({
  kind: 'run',
  id: nextId++,
  pageIndex: 0,
  rect,
  fontName: 'F1',
  fontKind: 'standard14',
  text,
  editable: true,
  pending: false,
});
const box = (left: number, top: number, width = 40, height = 12): PageRect => ({ left, top, width, height });
const image: ContentImage = { kind: 'image', id: 90, pageIndex: 0, rect: box(0, 0, 100, 100), inline: false, pending: false };
const path: ContentPath = { kind: 'path', id: 91, pageIndex: 0, rect: box(0, 50, 300, 0), paint: 'stroke', pending: false };

describe('plainTextOf', () => {
  it('is empty for nothing, or for images and paths only', () => {
    expect(plainTextOf([])).toBe('');
    expect(plainTextOf([image, path])).toBe('');
  });

  it('is empty when the runs hold only whitespace', () => {
    expect(plainTextOf([run('  ', box(0, 0)), image])).toBe('');
  });

  it('reads lines top to bottom, joined with newlines, whatever order they were selected in', () => {
    const items = [run('third', box(10, 140)), image, run('first', box(10, 100)), run('second', box(10, 120))];
    expect(plainTextOf(items)).toBe('first\nsecond\nthird');
  });

  it('reads the runs of one line left to right, a space where they stand apart', () => {
    const items = [run('world', box(60, 101)), run('Hello', box(10, 100))];
    expect(plainTextOf(items)).toBe('Hello world');
  });

  it('adds no space between runs that touch, or where a run already ends in one', () => {
    expect(plainTextOf([run('Hel', box(10, 100, 20)), run('lo', box(30, 100, 15))])).toBe('Hello');
    expect(plainTextOf([run('Hello ', box(10, 100, 45)), run('world', box(70, 100))])).toBe('Hello world');
  });

  it('lets a drop cap join the line it starts, never swallowing the lines beside it', () => {
    const items = [run('dolor', box(32, 132)), run('L', box(10, 100, 20, 40)), run('ipsum', box(32, 116)), run('orem', box(32, 100))];
    expect(plainTextOf(items)).toBe('Lorem\nipsum\ndolor');
  });

  // Runs laid out upright on a 612 x 792 page, then drawn as the page turned clockwise shows them.
  const W = 612;
  const H = 792;
  const turned = (rect: PageRect, turn: number): PageRect => {
    const { left, top, width, height } = rect;
    if (turn === 90) return { left: H - (top + height), top: left, width: height, height: width };
    if (turn === 180) return { left: W - (left + width), top: H - (top + height), width, height };
    if (turn === 270) return { left: top, top: W - (left + width), width: height, height: width };
    return rect;
  };
  const upright = [
    run('Hello', box(10, 100)),
    run('world', box(60, 100)),
    run('second', box(10, 120)),
    run('third', box(10, 140)),
  ];
  for (const turn of [90, 180, 270]) {
    it(`reads a page turned ${turn}° in its own reading order`, () => {
      const drawn = upright.map((item) => ({ ...item, rect: turned(item.rect, turn) }));
      expect(plainTextOf([...drawn].reverse(), turn)).toBe('Hello world\nsecond\nthird');
    });
  }

  it('keeps a run taller than its neighbour on their line', () => {
    const items = [run('Big', box(10, 96, 40, 20)), run('small', box(60, 100, 40, 10)), run('next', box(10, 130))];
    expect(plainTextOf(items)).toBe('Big small\nnext');
  });
});

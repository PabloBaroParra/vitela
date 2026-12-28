import { describe, expect, it } from 'vitest';
import type { ContentImage, ContentItem, PageContent, PageRect } from '@vitela/core';
import { snapLines, snapMove, snapSize, SNAP_REACH_PX } from './snapping';

const PAGE = { widthPt: 600, heightPt: 800 };
const FREE = { shiftKey: false, altKey: false };
const SHIFT = { shiftKey: true, altKey: false };
const ALT = { shiftKey: false, altKey: true };
const REACH = 8;

const rect = (left: number, top: number, width: number, height: number): PageRect => ({ left, top, width, height });
const image = (id: number, box: PageRect): ContentImage => ({ kind: 'image', id, pageIndex: 0, rect: box, inline: false, pending: false });
const pageOf = (...images: ContentImage[]): PageContent => ({ runs: [], images, paths: [] });

/** What is dragged, 40 by 20 at 100, 100, beside `others`. */
const MOVING = image(1, rect(100, 100, 40, 20));
const linesBeside = (...others: PageRect[]) => snapLines(pageOf(MOVING, ...others.map((box, index) => image(index + 2, box))), PAGE, [MOVING]);
const move = (others: PageRect[], dx: number, dy: number, keys = FREE) => snapMove(MOVING.rect, linesBeside(...others), dx, dy, REACH, keys);

describe('snapMove', () => {
  // Clear of the page's own lines, and of each other's.
  const other = rect(200, 333, 77, 51);

  it('brings any edge flush with any edge of another item, each axis by itself', () => {
    // Left to left, right to left, left to right.
    expect(move([other], 95, 50)).toMatchObject({ dx: 100, dy: 50, guides: { x: 200, y: null } });
    expect(move([other], 63, 50)).toMatchObject({ dx: 60, dy: 50, guides: { x: 200, y: null } });
    expect(move([other], 174, 50)).toMatchObject({ dx: 177, dy: 50, guides: { x: 277, y: null } });
    // Both at once: right to left, bottom to top.
    expect(move([other], 58, 210)).toMatchObject({ dx: 60, dy: 213, guides: { x: 200, y: 333 } });
  });

  it('brings centre to centre, never an edge to a centre', () => {
    expect(move([other], 116, 50)).toMatchObject({ dx: 118.5, dy: 50, guides: { x: 238.5, y: null } });
    expect(move([rect(180, 333, 117, 51)], 138, 50)).toMatchObject({ dx: 138, dy: 50, guides: { x: null, y: null } });
  });

  it('snaps to the edges and the centre of the page', () => {
    expect(move([], -95, -103)).toMatchObject({ dx: -100, dy: -100, guides: { x: 0, y: 0 } });
    expect(move([], 455, 685)).toMatchObject({ dx: 460, dy: 680, guides: { x: 600, y: 800 } });
    expect(move([], 184, 287)).toMatchObject({ dx: 180, dy: 290, guides: { x: 300, y: 400 } });
  });

  it('lets go beyond its reach, and holds at it', () => {
    expect(move([other], 92, 50).dx).toBe(100);
    expect(move([other], 91.9, 50)).toMatchObject({ dx: 91.9, dy: 50, guides: { x: null, y: null } });
  });

  it('takes the nearest line; as near, an edge before a centre and the near side before the far one', () => {
    expect(move([rect(200, 333, 77, 51), rect(203, 500, 77, 51)], 102, 50).dx).toBe(103);
    // The same size: both edges and the centre match, and one line is drawn.
    expect(move([rect(200, 333, 40, 20)], 97, 50)).toMatchObject({ dx: 100, dy: 50, guides: { x: 200, y: null } });
    // 3 short of one line and 3 past another: always the same one.
    expect(move([rect(200, 333, 77, 51), rect(206, 500, 77, 51)], 103, 50).dx).toBe(100);
  });

  it('says which part of the box is where, for a box that is another size by then', () => {
    // Left to left, right to left, centre to centre; no line: its corner.
    expect(move([other], 95, 50).to).toEqual({ x: 200, y: 150, atX: 0, atY: 0 });
    expect(move([other], 63, 211).to).toEqual({ x: 200, y: 333, atX: 1, atY: 1 });
    expect(move([], 184, 50).to).toEqual({ x: 300, y: 150, atX: 0.5, atY: 0 });
  });

  it('leaves out what is dragged, a whole group of it, by its kind too', () => {
    const second = image(2, rect(200, 100, 40, 20));
    const run: ContentItem = { kind: 'run', id: 2, pageIndex: 0, rect: rect(250, 333, 30, 11), fontName: 'F1', fontKind: 'standard14', text: 'Hi', editable: true, pending: false };
    const lines = snapLines({ runs: [run], images: [MOVING, second], paths: [] }, PAGE, [MOVING, second]);
    const group = rect(100, 100, 140, 20);
    expect(snapMove(group, lines, -5, 50, REACH, FREE)).toMatchObject({ dx: -5, dy: 50, guides: { x: null, y: null } });
    // The run has the number of one of the images, and is still there: right to left.
    expect(snapMove(group, lines, 13, 50, REACH, FREE).guides.x).toBe(250);
  });

  it('ignores what lies off the page: its line would not be seen', () => {
    expect(move([rect(-20, 900, 5, 5)], -113, 50).guides.x).toBeNull();
  });

  it('snaps to nothing with Alt', () => {
    expect(move([other], 98, 50, ALT)).toMatchObject({ dx: 98, dy: 50, guides: { x: null, y: null } });
  });

  it('keeps a straight line with Shift, along the side the pointer went further, which snaps', () => {
    expect(move([other], 95, 30, SHIFT)).toMatchObject({ dx: 100, dy: 0, guides: { x: 200, y: null } });
    expect(move([other], 95, -96, SHIFT)).toMatchObject({ dx: 0, dy: -100, guides: { x: null, y: 0 } });
    // Neither way further: across. The way it does not go meets no line.
    expect(move([rect(150, 98, 77, 51)], 30, 30, SHIFT)).toMatchObject({ dx: 30, dy: 0, guides: { x: null, y: null } });
    expect(move([other], 98, 30, { shiftKey: true, altKey: true })).toMatchObject({ dx: 98, dy: 0, guides: { x: null, y: null } });
  });
});

describe('snapSize', () => {
  const was = rect(100, 100, 200, 100);
  const lines = snapLines(pageOf(image(2, rect(350, 260, 100, 100))), PAGE, []);

  it('brings only the sides the handle moves to an edge, the others where they were', () => {
    expect(snapSize(was, rect(100, 100, 245, 100), 'e', lines, REACH, false)).toEqual({ rect: rect(100, 100, 250, 100), guides: { x: 350, y: null } });
    expect(snapSize(was, rect(100, 100, 253, 157), 'se', lines, REACH, false)).toEqual({ rect: rect(100, 100, 250, 160), guides: { x: 350, y: 260 } });
    // To the page's own edges.
    expect(snapSize(was, rect(4, -3, 296, 203), 'nw', lines, REACH, false)).toEqual({ rect: rect(0, 0, 300, 200), guides: { x: 0, y: 0 } });
    expect(snapSize(was, rect(100, 100, 230, 100), 'e', lines, REACH, false)).toEqual({ rect: rect(100, 100, 230, 100), guides: { x: null, y: null } });
  });

  it('in proportion, one side meets its line and the other follows', () => {
    const { rect: box, guides } = snapSize(was, rect(100, 100, 246, 123), 'se', lines, REACH, true);
    expect(box).toEqual(rect(100, 100, 250, 125));
    expect(guides).toEqual({ x: 350, y: null });
  });

  it('in proportion, no line whose other side would leap further than the reach', () => {
    const flat = rect(100, 200, 400, 20);
    const under = snapLines(pageOf(image(2, rect(10, 225, 20, 100))), PAGE, []);
    // 1 pt down is 20 pt across.
    expect(snapSize(flat, rect(100, 200, 480, 24), 'se', under, REACH, true).guides).toEqual({ x: null, y: null });
    expect(snapSize(flat, rect(100, 200, 480, 24), 'se', under, REACH, false).guides).toEqual({ x: null, y: 225 });
  });

  it('never makes a side smaller than a handle may', () => {
    const near = snapLines(pageOf(image(2, rect(102, 300, 100, 100))), PAGE, []);
    expect(snapSize(was, rect(100, 100, 4, 100), 'e', near, REACH, false)).toEqual({ rect: rect(100, 100, 4, 100), guides: { x: null, y: null } });
    // Nor the one that follows: 4.4 by 40 would be 3.9 high.
    const bar = rect(100, 100, 400, 44);
    const short = snapLines(pageOf(image(2, rect(135.5, 300, 100, 100))), PAGE, []);
    expect(snapSize(bar, rect(100, 100, 40, 4.4), 'se', short, REACH, true).guides).toEqual({ x: null, y: null });
  });

  it('leaves a rule flat', () => {
    expect(snapSize(rect(100, 258, 200, 0), rect(100, 258, 247, 0), 'e', lines, REACH, false)).toEqual({ rect: rect(100, 258, 250, 0), guides: { x: 350, y: null } });
  });
});

it('keeps up with a page of 5,000 items', () => {
  const many = Array.from({ length: 5_000 }, (_, id) => image(id + 2, rect((id * 7.3) % 560, (id * 3.1) % 780, 11.7, 9.3)));
  const content = pageOf(MOVING, ...many);
  let at = performance.now();
  const lines = snapLines(content, PAGE, [MOVING]);
  const gathered = performance.now() - at;
  at = performance.now();
  for (let step = 0; step < 1_000; step++) snapMove(MOVING.rect, lines, step / 3, step / 5, SNAP_REACH_PX, FREE);
  const each = (performance.now() - at) / 1_000;
  // Far over what it takes, for a busy machine: a frame is 16 ms.
  expect(gathered).toBeLessThan(200);
  expect(each).toBeLessThan(1);
});

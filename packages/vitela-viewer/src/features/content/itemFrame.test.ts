import { describe, expect, it } from 'vitest';
import type { ContentImage, ContentPath, ContentRun, PageRect } from '@vitela/core';
import { centredBox, editedBox, frameEdit, movedItems, refusalOf, resizedAs } from './itemFrame';
import { parseSigned } from './turnAngle';

const page = { widthPt: 600, heightPt: 800 };
const box: PageRect = { left: 10, top: 20, width: 80, height: 40 };
const base = { pageIndex: 0, pending: false };
const image: ContentImage = { ...base, kind: 'image', id: 2, inline: false, rect: box };
const path: ContentPath = { ...base, kind: 'path', id: 3, paint: 'fill', rect: box };
const run: ContentRun = { ...base, kind: 'run', id: 1, rect: box, fontName: 'F1', fontKind: 'standard14', text: 'Hi', editable: true };
const members = { runIds: [], imageIds: [2], pathIds: [] };

describe('resizedAs', () => {
  it('does to the box as it is now what a handle did to the one it was taken on', () => {
    const to = { left: 30, top: 20, width: 60, height: 40 };
    expect(resizedAs(box, to, box)).toBe(to);
    expect(resizedAs(box, to, { ...box, left: 110 })).toEqual({ left: 130, top: 20, width: 60, height: 40 });
    expect(resizedAs(box, to, { ...box, width: 160, height: 80 })).toEqual({ left: 50, top: 20, width: 120, height: 80 });
    expect(resizedAs({ ...box, height: 0 }, { ...to, height: 0 }, { ...box, top: 5, height: 0 })).toEqual({ ...to, top: 5, height: 0 });
  });
});

describe('the box a typed value makes', () => {
  it('moves by its own axis alone and resizes from the top left corner', () => {
    expect(editedBox(box, 'left', -5.5, true)).toEqual({ ...box, left: -5.5 });
    expect(editedBox(box, 'top', 7, true)).toEqual({ ...box, top: 7 });
    expect(editedBox(box, 'width', 160, false)).toEqual({ ...box, width: 160 });
  });

  it('keeps the proportion only when asked to, and a flat box has none', () => {
    expect(editedBox(box, 'width', 160, true)).toEqual({ ...box, width: 160, height: 80 });
    expect(editedBox(box, 'height', 10, true)).toEqual({ ...box, width: 20, height: 10 });
    expect(editedBox({ ...box, height: 0 }, 'width', 160, true)).toEqual({ ...box, width: 160, height: 0 });
  });

  it('is refused off the page, too small, too large or of a flat side', () => {
    const refused = (kind: 'image' | 'path', field: keyof PageRect, value: number, was = box) => refusalOf(kind, was, editedBox(was, field, value, false), page);
    expect(refused('image', 'left', 601)).toBe('offPage');
    expect(refused('image', 'left', -81)).toBe('offPage');
    expect(refused('image', 'top', 801)).toBe('offPage');
    // Over an edge is where a drag can leave it, too.
    expect(refused('image', 'left', -40)).toBeNull();
    expect(refused('image', 'width', 3.9)).toBe('size');
    expect(refused('image', 'width', 4)).toBeNull();
    expect(refused('path', 'width', 1)).toBeNull();
    expect(refused('path', 'width', 0)).toBe('size');
    expect(refused('image', 'height', 14_401)).toBe('size');
    const rule = { ...box, height: 0 };
    expect(refused('path', 'height', 5, rule)).toBe('size');
    expect(refused('path', 'width', 50, rule)).toBeNull();
    // A thin border keeps the side nobody typed.
    expect(refused('path', 'width', 50, { ...box, height: 0.5 })).toBeNull();
  });
});

describe('centring', () => {
  it('goes to the middle along one axis and leaves the other exactly', () => {
    expect(centredBox(box, 'horizontal', page)).toEqual({ ...box, left: 260 });
    expect(centredBox(box, 'vertical', page)).toEqual({ ...box, top: 380 });
  });

  it('is nothing for what is there already, but for a hair', () => {
    expect(centredBox({ ...box, left: 260.005 }, 'horizontal', page)).toBeNull();
  });
});

describe('the edit of a new box', () => {
  const moved = { ...box, left: 15 };
  const wider = { ...box, width: 100 };

  it('is the kind of the item, a move while its size stays', () => {
    expect(frameEdit(0, members, [image], false, moved)).toEqual({ kind: 'moveImage', page: 0, imageId: 2, dx: 5, dy: 0 });
    expect(frameEdit(0, members, [image], false, wider)).toEqual({ kind: 'resizeImage', page: 0, imageId: 2, rect: wider });
    const shape = { runIds: [], imageIds: [], pathIds: [3] };
    expect(frameEdit(0, shape, [path], false, moved)).toEqual({ kind: 'movePath', page: 0, pathId: 3, dx: 5, dy: 0 });
    expect(frameEdit(0, shape, [path], false, wider)).toEqual({ kind: 'resizePath', page: 0, pathId: 3, rect: wider });
    expect(frameEdit(0, { runIds: [1], imageIds: [], pathIds: [] }, [run], false, moved)).toEqual({ kind: 'moveTextRun', page: 0, runId: 1, dx: 5, dy: 0 });
  });

  it('moves a selection as one, also a paste of one item', () => {
    expect(frameEdit(0, members, [image], true, moved)).toEqual({ kind: 'moveContentSelection', page: 0, members, dx: 5, dy: 0 });
  });

  it('leaves every item where it goes', () => {
    const other = { ...path, rect: { left: 50, top: 100, width: 10, height: 10 } };
    const all = movedItems([image, other], { left: 10, top: 25, width: 80, height: 90 });
    expect(all.map(({ rect }) => rect)).toEqual([{ ...box, top: 25 }, { ...other.rect, top: 105 }]);
    expect(movedItems([image], wider)[0]!.rect).toEqual(wider);
  });
});

it('a length is read with a point or a comma, and either minus sign', () => {
  expect([' 12,5 ', '12.5', '-3', '−3', '.5'].map(parseSigned)).toEqual([12.5, 12.5, -3, -3, 0.5]);
  expect(['', 'abc', '1.234,5', 'Infinity', '1e3', '5°'].map(parseSigned)).toEqual([null, null, null, null, null, null]);
});

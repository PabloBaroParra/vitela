import { describe, expect, it } from 'vitest';
import type { ContentClip, PageRect } from '@vitela/core';
import { duplicateLanding } from './duplicate';
import { pastedRect } from './selection';

const letter = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };

/** A clip whose items were drawn at `rect` on a page turned `rotation`: its own box is upright. */
function clipAt(rect: PageRect, rotation = 0): ContentClip {
  const turned = rotation % 180 !== 0;
  const [width, height] = turned ? [rect.height, rect.width] : [rect.width, rect.height];
  return { pdf: new Uint8Array(), bbox: [0, 0, width, height], rect, fromEncrypted: false };
}

describe('duplicateLanding', () => {
  it('lands ten points right and down', () => {
    const clip = clipAt({ left: 100, top: 200, width: 80, height: 40 });
    expect(duplicateLanding(clip, letter)).toEqual({ at: { x: 110, y: 210 }, rect: { left: 110, top: 210, width: 80, height: 40 } });
  });

  it('stays on the page: against its right and bottom edges only the free way moves', () => {
    expect(duplicateLanding(clipAt({ left: 532, top: 200, width: 80, height: 40 }), letter).rect).toMatchObject({ left: 532, top: 210 });
    expect(duplicateLanding(clipAt({ left: 100, top: 747, width: 80, height: 40 }), letter).rect).toMatchObject({ left: 110, top: 752 });
  });

  it('never moves content already over an edge by more than the step', () => {
    expect(duplicateLanding(clipAt({ left: -30, top: -20, width: 80, height: 40 }), letter).rect).toMatchObject({ left: -20, top: -10 });
    // Hanging off the right edge, or wider than the page: it stays where it is on that axis.
    expect(duplicateLanding(clipAt({ left: 580, top: 200, width: 80, height: 40 }), letter).rect).toMatchObject({ left: 580, top: 210 });
    expect(duplicateLanding(clipAt({ left: -5, top: 200, width: 700, height: 40 }), letter).rect).toMatchObject({ left: -5, top: 210 });
  });

  it.each([90, 180, 270])('on a page turned %i° names the clip’s own top-left corner, so the paste is drawn one step away', (rotationDegrees) => {
    const clip = clipAt({ left: 100, top: 200, width: 80, height: 40 }, rotationDegrees);
    const { at, rect } = duplicateLanding(clip, { ...letter, rotationDegrees });
    expect(rect).toEqual({ left: 110, top: 210, width: 80, height: 40 });
    expect(pastedRect(at, clip, rotationDegrees)).toEqual(rect);
  });
});

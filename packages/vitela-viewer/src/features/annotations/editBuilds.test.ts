import { describe, expect, it } from 'vitest';
import type { Annotation, PageSize } from '@vitela/core';
import { dragBuild, duplicate, moveBy, moveTo, recolor, remove, resizeBy, resizeTo, restroke, restyleText, retext } from './editBuilds';
import { DEFAULT_STROKE } from './stroke';
import { DEFAULT_TEXT_STYLE } from './textBoxStyle';

const LETTER: PageSize = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };
const RED = { r: 220, g: 40, b: 40 };
const box = { left: 100, top: 200, width: 80, height: 40 };
const shape: Annotation = { id: 3, pageIndex: 0, kind: 'shape', rect: box, color: RED, stroke: DEFAULT_STROKE };
const stamp: Annotation = { id: 6, pageIndex: 0, kind: 'stamp', rect: box };
const note: Annotation = { id: 5, pageIndex: 0, kind: 'note', rect: box, contents: 'n' };
const ink: Annotation = {
  id: 4,
  pageIndex: 0,
  kind: 'ink',
  points: [
    { x: 10, y: 20 },
    { x: 30, y: 40 },
  ],
  color: RED,
  stroke: DEFAULT_STROKE,
};
const text: Annotation = {
  id: 7,
  pageIndex: 0,
  kind: 'freeText',
  rect: box,
  contents: 't',
  style: DEFAULT_TEXT_STYLE,
  layout: { fontSizePt: 12, lines: [], overflow: false },
};

describe('moving', () => {
  it('moves by a step, kept on the page', () => {
    expect(moveBy(5, -3)(shape, LETTER)).toEqual({ kind: 'moveAnnotation', id: 3, dx: 5, dy: -3 });
    expect(moveBy(-500, 0)(ink, LETTER)).toEqual({ kind: 'moveAnnotation', id: 4, dx: -10, dy: 0 });
  });

  it('asks for nothing when nothing moves (or the box is already at the edge)', () => {
    expect(moveBy(0, 0)(shape, LETTER)).toBeNull();
    expect(moveBy(-1, 0)({ ...shape, rect: { ...box, left: 0 } } as Annotation, LETTER)).toBeNull();
  });

  it('moves to a place from wherever the annotation is by then', () => {
    expect(moveTo(10, 20)(shape, LETTER)).toEqual({ kind: 'moveAnnotation', id: 3, dx: -90, dy: -180 });
    expect(moveTo(100, 200)(shape, LETTER)).toBeNull();
  });
});

describe('resizing', () => {
  it('resizes by a step, a stamp in proportion', () => {
    expect(resizeBy('se', 10, 0)(shape, LETTER)).toEqual({ kind: 'resizeAnnotation', id: 3, rect: { ...box, width: 90 } });
    expect(resizeBy('se', 40, 0)(stamp, LETTER)).toEqual({
      kind: 'resizeAnnotation',
      id: 6,
      rect: { ...box, width: 120, height: 60 },
    });
  });

  it('resizes to a size with the top-left corner kept', () => {
    expect(resizeTo(50, 60)(shape, LETTER)).toEqual({
      kind: 'resizeAnnotation',
      id: 3,
      rect: { ...box, width: 50, height: 60 },
    });
    expect(resizeTo(80, 40)(shape, LETTER)).toBeNull();
  });

  it('never resizes ink, which has no box', () => {
    expect(resizeBy('se', 10, 0)(ink, LETTER)).toBeNull();
    expect(resizeTo(50, 60)(ink, LETTER)).toBeNull();
  });
});

describe('dragBuild', () => {
  it('moves by the body and resizes by a corner', () => {
    expect(dragBuild(null, 7, 8)(shape, LETTER)).toEqual({ kind: 'moveAnnotation', id: 3, dx: 7, dy: 8 });
    expect(dragBuild('nw', -10, -20)(shape, LETTER)).toEqual({
      kind: 'resizeAnnotation',
      id: 3,
      rect: { left: 90, top: 180, width: 90, height: 60 },
    });
    expect(dragBuild('se', 40, 5)(stamp, LETTER)).toMatchObject({ rect: { width: 120, height: 60 } });
  });

  it('makes nothing of a drag that ends where it began', () => {
    expect(dragBuild(null, 0, 0)(shape, LETTER)).toBeNull();
    expect(dragBuild('se', 0, 0)(shape, LETTER)).toBeNull();
  });
});

describe('recolor, retext and remove', () => {
  it('recolours only what has a colour, and only to another one', () => {
    const blue = { r: 0, g: 0, b: 255 };
    expect(recolor(blue)(shape, LETTER)).toEqual({ kind: 'recolorAnnotation', id: 3, color: blue });
    expect(recolor(RED)(shape, LETTER)).toBeNull();
    expect(recolor(blue)(stamp, LETTER)).toBeNull();
  });

  it('restrokes only a shape or ink, and only into another line', () => {
    expect(restroke({ widthPt: 4 })(shape, LETTER)).toEqual({ kind: 'restrokeAnnotation', id: 3, stroke: { widthPt: 4 } });
    expect(restroke({ dash: 'dotted' })(ink, LETTER)).toEqual({ kind: 'restrokeAnnotation', id: 4, stroke: { dash: 'dotted' } });
    expect(restroke({ widthPt: 1, opacityPercent: 100 })(shape, LETTER)).toBeNull();
    expect(restroke({ widthPt: 4 })(stamp, LETTER)).toBeNull();
  });

  it('retypes only a text box, and only to another text', () => {
    expect(retext('new')(text, LETTER)).toEqual({ kind: 'retextAnnotation', id: 7, contents: 'new' });
    expect(retext('t')(text, LETTER)).toBeNull();
    expect(retext('new')(note, LETTER)).toBeNull();
  });

  it('removes any kind', () => {
    expect(remove(note, LETTER)).toEqual({ kind: 'removeAnnotation', id: 5 });
  });

  it('duplicates ten points right and down as drawn, the Linux shell\'s step, kept on the page', () => {
    expect(duplicate(shape, LETTER)).toEqual({ kind: 'duplicateAnnotation', id: 3, dx: 10, dy: 10 });
    const { width, height } = shape.rect;
    const nearCorner = { ...shape, rect: { width, height, left: LETTER.widthPt - width - 4, top: LETTER.heightPt - height } };
    expect(duplicate(nearCorner, LETTER)).toEqual({ kind: 'duplicateAnnotation', id: 3, dx: 4, dy: 0 });
  });
});

describe('restyleText', () => {
  const BLUE = { r: 30, g: 100, b: 230 };

  it('changes what it names of a text box, its colour among it, and asks nothing for what it has', () => {
    expect(restyleText({ sizePt: 20 })(text, LETTER)).toEqual({ kind: 'restyleFreeText', id: text.id, style: { sizePt: 20 } });
    expect(recolor(BLUE)(text, LETTER)).toEqual({ kind: 'restyleFreeText', id: text.id, style: { color: BLUE } });
    expect(restyleText({ font: 'helvetica', sizePt: 12 })(text, LETTER)).toBeNull();
    expect(recolor({ r: 0, g: 0, b: 0 })(text, LETTER)).toBeNull();
    expect(restyleText({ sizePt: 20 })(shape, LETTER)).toBeNull();
  });
});

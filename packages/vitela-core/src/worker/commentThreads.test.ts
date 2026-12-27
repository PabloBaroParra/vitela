import { describe, expect, it } from 'vitest';
import { PageFrame } from './annotations.js';
import { commentThreads, type CoreCommentThread } from './commentThreads.js';
import type { CoreGeometry } from './pageText.js';

/** An upright Letter page: PDF y grows up from the bottom, drawn y down from the top. */
const flipping: CoreGeometry = {
  placeRects: ([x, y, width, height], _width, pageHeight) => new Float32Array([x!, pageHeight - y! - height!, width!, height!]),
  pointToPdf: (x, y, _width, pageHeight) => new Float32Array([x, pageHeight - y]),
};
const page = new PageFrame({ widthPt: 612, heightPt: 792, rotationDegrees: 0 }, flipping);

describe('commentThreads', () => {
  it('copies a thread with its replies, absent values as null, and frees every object once', () => {
    const freed: string[] = [];
    const entry = (over: Partial<CoreCommentThread>): CoreCommentThread => ({
      page: 0,
      rect: new Float64Array([40, 600, 20, 20]),
      subtype: 'Text',
      contents: 'Hi',
      author: undefined,
      date: undefined,
      color: undefined,
      resolved: false,
      replies: [],
      listed: [],
      free: () => freed.push('thread'),
      ...over,
    });
    const reply = { contents: 'Fixed', author: 'Ben', date: undefined, free: () => freed.push('reply') };
    const state = {
      page: 0,
      rect: new Float64Array([40, 600, 20, 20]),
      contents: 'Completed set by Ben',
      author: undefined,
      date: 'D:2026',
      annotationId: undefined,
      free: () => freed.push('listed'),
    };
    const threads = commentThreads(
      [
        entry({ subtype: 'Highlight', author: 'Ana', date: 'D:20261210090500Z', color: 0xffe600, resolved: true, replies: [reply], listed: [state] }),
        entry({}),
        // A page that is gone.
        entry({ page: 7 }),
      ],
      (index) => (index === 0 ? page : undefined),
    );
    const rect = { left: 40, top: 172, width: 20, height: 20 };
    expect(threads).toEqual([
      {
        pageIndex: 0,
        rect,
        subtype: 'Highlight',
        contents: 'Hi',
        author: 'Ana',
        date: 'D:20261210090500Z',
        color: { r: 255, g: 230, b: 0 },
        resolved: true,
        replies: [{ contents: 'Fixed', author: 'Ben', date: null }],
        listed: [{ contents: 'Completed set by Ben', author: null }],
      },
      { pageIndex: 0, rect, subtype: 'Text', contents: 'Hi', author: null, date: null, color: null, resolved: false, replies: [], listed: [] },
    ]);
    expect(freed).toEqual(['reply', 'listed', 'thread', 'thread', 'thread']);
  });
});

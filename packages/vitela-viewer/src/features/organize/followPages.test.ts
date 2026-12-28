import { describe, expect, it } from 'vitest';
import { editNow, runNow } from './followPages';

const pages = (...pageIds: number[]) => ({ pageIds });
const ASKED = pages(1, 2, 3, 4, 5);

describe('editNow', () => {
  it('is the same edit while the pages are the same', () => {
    for (const edit of [
      { kind: 'rotate', from: 1, count: 2, degrees: 90 },
      { kind: 'move', from: 1, count: 2, to: 0 },
      { kind: 'move', from: 1, count: 2, to: 3 },
      { kind: 'insertBlank', at: 0, orientation: 'portrait' },
      { kind: 'insertBlank', at: 5, orientation: 'portrait' },
    ] as const)
      expect(editNow(edit, ASKED, ASKED)).toEqual(edit);
  });

  it('follows its pages, and the page a move or a blank page goes beside', () => {
    const now = pages(9, 2, 3, 4, 8, 5);
    expect(editNow({ kind: 'remove', from: 2, count: 2 }, ASKED, now)).toEqual({ kind: 'remove', from: 2, count: 2 });
    expect(editNow({ kind: 'move', from: 1, count: 1, to: 3 }, ASKED, now)).toEqual({ kind: 'move', from: 1, count: 1, to: 4 });
    expect(editNow({ kind: 'move', from: 1, count: 1, to: 4 }, ASKED, now)).toEqual({ kind: 'move', from: 1, count: 1, to: 5 });
    expect(editNow({ kind: 'insertBlank', at: 4, orientation: 'portrait' }, ASKED, now)).toMatchObject({ at: 4 });
  });

  it('is none when a page of it went, or another came between them, or the one beside it went', () => {
    expect(editNow({ kind: 'remove', from: 0, count: 2 }, ASKED, pages(2, 3))).toBeNull();
    expect(editNow({ kind: 'remove', from: 0, count: 2 }, ASKED, pages(1, 9, 2))).toBeNull();
    expect(editNow({ kind: 'move', from: 0, count: 1, to: 1 }, ASKED, pages(1, 2, 4, 5))).toBeNull();
    expect(editNow({ kind: 'insertBlank', at: 1, orientation: 'portrait' }, ASKED, pages(2))).toBeNull();
    expect(runNow([], ASKED)).toBeNull();
  });
});

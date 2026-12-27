import { describe, expect, it } from 'vitest';
import type { CopiedSource, DocumentBlock } from '@vitela/core';
import { viewerCatalogs } from '../../i18n/catalog';
import { createTranslator } from '../../i18n/translate';
import { blockLabel, blockUnits, pageUnits, reselect } from './units';

const block = (start: number, count: number, source: DocumentBlock['source'] = { kind: 'base' }, part: number | null = null) => ({
  source,
  part,
  start,
  count,
});

/** [base 0..1] [a.pdf 2..4] [base 5]: six pages in three blocks. */
const BLOCKS: DocumentBlock[] = [
  block(0, 2, { kind: 'base' }, 1),
  block(2, 3, { kind: 'imported', id: 1 }),
  block(5, 1, { kind: 'base' }, 2),
];

describe('pageUnits', () => {
  it('makes every page its own unit', () => {
    const units = pageUnits(4);
    expect(units.count).toBe(4);
    expect(units.pageRun({ from: 1, count: 2 })).toEqual({ from: 1, count: 2 });
    expect(units.pageSlot(4)).toBe(4);
    expect(units.covering({ from: 2, count: 1 })).toEqual({ from: 2, count: 1 });
  });
});

describe('blockUnits', () => {
  const units = blockUnits(BLOCKS, 6);

  it('counts one unit per block', () => {
    expect(units.count).toBe(3);
  });

  it('turns a run of blocks into the run of their pages', () => {
    expect(units.pageRun({ from: 1, count: 1 })).toEqual({ from: 2, count: 3 });
    expect(units.pageRun({ from: 1, count: 2 })).toEqual({ from: 2, count: 4 });
  });

  it('turns a slot between blocks into a slot between pages', () => {
    expect(units.pageSlot(0)).toBe(0);
    expect(units.pageSlot(2)).toBe(5);
    expect(units.pageSlot(3)).toBe(6);
  });

  it('finds the blocks that hold a run of pages', () => {
    expect(units.covering({ from: 2, count: 3 })).toEqual({ from: 1, count: 1 });
    expect(units.covering({ from: 1, count: 2 })).toEqual({ from: 0, count: 2 });
    expect(units.covering({ from: 5, count: 1 })).toEqual({ from: 2, count: 1 });
  });
});

describe('blockLabel', () => {
  const t = createTranslator(viewerCatalogs, 'en');
  const names = new Map([[1, 'added.pdf']]);

  it('names the opened PDF, an imported one by the file it came from, and blank pages', () => {
    expect(blockLabel(block(0, 1), 'main.pdf', names, t)).toBe('main.pdf');
    expect(blockLabel(block(0, 1, { kind: 'imported', id: 1 }), 'main.pdf', names, t)).toBe('added.pdf');
    expect(blockLabel(block(0, 1, { kind: 'blank' }), 'main.pdf', names, t)).toBe('Blank pages');
  });

  it('names duplicated pages after what they are copies of', () => {
    const copy = (copyOf: CopiedSource) => blockLabel(block(0, 1, { kind: 'imported', id: 7, copyOf }), 'main.pdf', names, t);
    expect(copy({ kind: 'base' })).toBe('main.pdf');
    expect(copy({ kind: 'imported', id: 1 })).toBe('added.pdf');
    expect(copy({ kind: 'imported', id: 9 })).toBe('Added PDF');
    expect(copy({ kind: 'blank' })).toBe('Blank pages');
  });

  it('numbers the parts of a PDF split across blocks', () => {
    expect(blockLabel(BLOCKS[2]!, 'main.pdf', names, t)).toBe('main.pdf (part 2)');
  });

  it('falls back to a generic name for an import it has no file name for', () => {
    expect(blockLabel(block(0, 1, { kind: 'imported', id: 9 }), 'main.pdf', names, t)).toBe('Added PDF');
  });
});

describe('reselect', () => {
  const pages = pageUnits(6);
  const blocks = blockUnits(BLOCKS, 6);

  it('selects the blocks that hold the selected pages', () => {
    expect(reselect({ anchor: 2, focus: 4 }, pages, blocks)).toEqual({ anchor: 1, focus: 1 });
    // A run across a block boundary takes every block it touches.
    expect(reselect({ anchor: 1, focus: 2 }, pages, blocks)).toEqual({ anchor: 0, focus: 1 });
  });

  it('selects the pages of the selected blocks', () => {
    expect(reselect({ anchor: 1, focus: 1 }, blocks, pages)).toEqual({ anchor: 2, focus: 4 });
    expect(reselect({ anchor: 2, focus: 0 }, blocks, pages)).toEqual({ anchor: 0, focus: 5 });
  });

  it('keeps the selection as it is within the same units', () => {
    expect(reselect({ anchor: 3, focus: 1 }, pages, pages)).toEqual({ anchor: 3, focus: 1 });
  });

  it('selects nothing when there is nothing to hold it', () => {
    expect(reselect({ anchor: 0, focus: 0 }, pageUnits(0), blockUnits([], 0))).toBeNull();
  });
});

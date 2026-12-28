import { describe, expect, it } from 'vitest';
import type { SearchHit } from '@vitela/core';
import { viewerCatalogs } from '../../i18n/catalog';
import { createTranslator } from '../../i18n/translate';
import { IDLE, currentHit, hitsByPage, hitsOf, nearest, selectedLine, selectionQuery, step, summary, type SearchState } from './searchState';

const t = createTranslator(viewerCatalogs, 'en');

const hit = (pageIndex: number): SearchHit => ({ pageIndex, rects: new Float32Array([0, 0, 1, 1]) });
const found = (count: number, current = 0): SearchState => ({
  kind: 'found',
  query: 'beta',
  hits: Array.from({ length: count }, (_, index) => hit(index)),
  current,
});

describe('step', () => {
  it('moves forward and back between matches', () => {
    expect(currentHit(step(found(3), 1))?.pageIndex).toBe(1);
    expect(currentHit(step(found(3, 2), -1))?.pageIndex).toBe(1);
  });

  it('wraps past the last match to the first and back', () => {
    expect(currentHit(step(found(3, 2), 1))?.pageIndex).toBe(0);
    expect(currentHit(step(found(3, 0), -1))?.pageIndex).toBe(2);
  });

  it('makes a new state even onto the same match, so the viewer scrolls to it again', () => {
    const one = found(1);
    const next = step(one, 1);
    expect(next).not.toBe(one);
    expect(next).toEqual(one);
  });

  it('leaves states without matches as they are', () => {
    const none = found(0);
    expect(step(none, 1)).toBe(none);
    expect(step(IDLE, 1)).toBe(IDLE);
  });
});

describe('currentHit', () => {
  it('is the current match while found, and null otherwise', () => {
    expect(currentHit(found(2, 1))?.pageIndex).toBe(1);
    expect(currentHit(found(0))).toBeNull();
    expect(currentHit({ kind: 'searching', query: 'beta' })).toBeNull();
  });
});

describe('nearest', () => {
  const at = (pageIndex: number, top: number, left = 0): SearchHit => ({ pageIndex, rects: new Float32Array([left, top, 30, 10]) });

  it('is the same match where it is still one', () => {
    const hits = [at(0, 700), at(2, 100), at(2, 100, 80), at(2, 130)];
    expect(nearest(hits, at(2, 100, 80))).toBe(2);
  });

  it('is else the closest down the document: on the page, then on the pages around it', () => {
    expect(nearest([at(1, 700), at(2, 90), at(2, 400)], at(2, 300))).toBe(2);
    expect(nearest([at(0, 5), at(1, 700), at(3, 600)], at(2, 100))).toBe(1);
    expect(nearest([at(1, 10), at(3, 20), at(3, 600)], at(2, 700))).toBe(1);
    expect(nearest([], at(2, 700))).toBe(0);
  });
});

describe('the query of selected text', () => {
  it('is its words, whatever set them apart', () => {
    expect(selectionQuery('  Bottom\r\nline\t two \n')).toBe('Bottom line two');
    expect(selectionQuery(' \n\t')).toBe('');
  });

  it('is offered to Ctrl+F from one short line only', () => {
    expect(selectedLine(' una niña \r\n')).toBe('una niña');
    expect(selectedLine('two\nlines')).toBe('');
    expect(selectedLine('x'.repeat(101))).toBe('');
    expect(selectedLine(undefined)).toBe('');
  });
});

describe('summary', () => {
  it('says where the current match is, or that there is none', () => {
    expect(summary(found(5, 1), t)).toBe('2 of 5');
    expect(summary(found(0), t)).toBe('No matches');
    expect(summary({ kind: 'searching', query: 'beta' }, t)).toBe('Searching…');
    expect(summary({ kind: 'failed', query: 'beta', message: 'boom' }, t)).toBe('Search failed: boom');
    expect(summary(IDLE, t)).toBe('');
  });
});

describe('hitsByPage', () => {
  it("groups the matches by page, keeping each match's rects", () => {
    const state: SearchState = { kind: 'found', query: 'beta', hits: [hit(0), hit(2), hit(2)], current: 0 };
    const pages = hitsByPage(hitsOf(state));
    expect([...pages.keys()]).toEqual([0, 2]);
    expect(pages.get(2)).toEqual([state.hits[1]!.rects, state.hits[2]!.rects]);
    expect(pages.get(2)![0]).toBe(state.hits[1]!.rects);
  });

  it('is empty unless found', () => {
    expect(hitsByPage(hitsOf(IDLE)).size).toBe(0);
  });

  it('keeps one array of matches per search while the current match moves', () => {
    const state = found(3);
    expect(hitsOf(step(state, 1))).toBe(hitsOf(state));
    expect(hitsOf({ kind: 'searching', query: 'x' })).toBe(hitsOf(IDLE));
  });
});

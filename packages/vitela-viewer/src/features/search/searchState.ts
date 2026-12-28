// What a search shows and how moving between its matches works. Pure; the
// search itself is the core's — nothing here
// matches text.

import type { PageRects, SearchHit } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';

export type SearchState =
  | { readonly kind: 'idle' }
  | { readonly kind: 'searching'; readonly query: string }
  /**
   * `current` indexes `hits` (0 with no hits). Every move between matches
   * makes a new state object, even onto the same match, so the viewer can
   * scroll to it again.
   */
  | { readonly kind: 'found'; readonly query: string; readonly hits: readonly SearchHit[]; readonly current: number }
  | { readonly kind: 'failed'; readonly query: string; readonly message: string };

export const IDLE: SearchState = { kind: 'idle' };

/** Moves `delta` matches on, wrapping at either end. Other states stay put. */
export function step(state: SearchState, delta: number): SearchState {
  if (state.kind !== 'found' || state.hits.length === 0) return state;
  const count = state.hits.length;
  return { ...state, current: (((state.current + delta) % count) + count) % count };
}

/** Taller than any page, in points: a page apart is further than anything on one. */
const PAGE_APART = 100_000;

/** Which of `hits` is the closest to `place`, down the document and then across: `place` itself if it is there. 0 without any. */
export function nearest(hits: readonly SearchHit[], place: SearchHit): number {
  let best = 0;
  let least = [Infinity, Infinity] as const;
  hits.forEach((hit, index) => {
    const down = Math.round(Math.abs((hit.pageIndex - place.pageIndex) * PAGE_APART + hit.rects[1]! - place.rects[1]!));
    const across = Math.abs(hit.rects[0]! - place.rects[0]!);
    if (down < least[0] || (down === least[0] && across < least[1])) {
      best = index;
      least = [down, across];
    }
  });
  return best;
}

/** The query for a search on selected `text`: its words, one space between them, as a one-line field shows them. */
export function selectionQuery(text: string): string {
  return text.split(/\s+/).filter(Boolean).join(' ');
}

/** The longest selection Ctrl+F takes for a query: past it, it was hardly selected to look for it. */
const MAX_LINE = 100;

/** What Ctrl+F takes from the selected text: a short one-line one; nothing (`''`) from any other. */
export function selectedLine(text: string | undefined): string {
  const line = text?.trim() ?? '';
  return line.length > MAX_LINE || /[\r\n]/.test(line) ? '' : selectionQuery(line);
}

/** The match the viewer shows as current, if any. */
export function currentHit(state: SearchState): SearchHit | null {
  return state.kind === 'found' ? (state.hits[state.current] ?? null) : null;
}

/** The matches of a finished search; none otherwise. */
export function hitsOf(state: SearchState): readonly SearchHit[] {
  return state.kind === 'found' ? state.hits : NO_HITS;
}

const NO_HITS: readonly SearchHit[] = [];

/**
 * Each page's matches, for the page's text layer. Build it once per search
 * (`hitsOf` keeps one array per search), so a page keeps the same array, and
 * skips re-rendering, while only the current match moves.
 */
export function hitsByPage(hits: readonly SearchHit[]): ReadonlyMap<number, readonly PageRects[]> {
  const pages = new Map<number, PageRects[]>();
  for (const hit of hits) {
    const onPage = pages.get(hit.pageIndex);
    if (onPage) onPage.push(hit.rects);
    else pages.set(hit.pageIndex, [hit.rects]);
  }
  return pages;
}

/** The result line next to the search box. */
export function summary(state: SearchState, t: ViewerT): string {
  switch (state.kind) {
    case 'idle':
      return '';
    case 'searching':
      return t('search.searching');
    case 'found':
      return state.hits.length === 0
        ? t('search.noMatches')
        : t('search.position', { current: state.current + 1, total: state.hits.length });
    case 'failed':
      return t('search.failed', { reason: state.message });
  }
}

// Searching the open document: what is typed and whether case matters (not,
// until "Match case" is on), asking the engine (the core's search), keeping
// only the answer to the latest query, and moving between matches. Container
// logic only, no markup.

import { useCallback, useEffect, useRef, useState } from 'react';
import { TEXT_EXTRACTION_DENIED, errorKind, errorMessage } from '@vitela/core';
import type { DocumentHandle, Engine, SearchHit } from '@vitela/core';
import { IDLE, currentHit, nearest, step, type SearchState } from './searchState';

export type Search = ReturnType<typeof useSearch>;

/**
 * `onDenied` runs when the engine refuses the search because the document
 * withholds its text — the viewer then blocks every text feature.
 */
export function useSearch(engine: Engine, document: DocumentHandle, onDenied: () => void) {
  const [state, setState] = useState<SearchState>(IDLE);
  const [typed, setTyped] = useState('');
  const [matchCase, setMatchCase] = useState(false);
  /** The last current match of this query: where "Match case" goes on from. */
  const place = useRef<SearchHit | null>(null);
  /** Bumped per query: an answer to an older one is dropped. */
  const latest = useRef(0);

  // Nothing set after unmount.
  useEffect(
    () => () => {
      latest.current++;
    },
    [],
  );

  const search = useCallback(
    (query: string, matchCase: boolean) => {
      const id = ++latest.current;
      if (query === '') {
        setState(IDLE);
        return;
      }
      setState({ kind: 'searching', query });
      engine.search(document, query, { matchCase }).then(
        (hits) => {
          if (id !== latest.current) return;
          setState({ kind: 'found', query, hits, current: place.current ? nearest(hits, place.current) : 0 });
        },
        (error: unknown) => {
          if (id !== latest.current) return;
          if (errorKind(error) === TEXT_EXTRACTION_DENIED) {
            setState(IDLE);
            onDenied();
          } else {
            setState({ kind: 'failed', query, message: errorMessage(error) });
          }
        },
      );
    },
    [engine, document, onDenied],
  );

  /** Searches for `query` from its first match. */
  const start = useCallback(
    (query: string) => {
      place.current = null;
      search(query, matchCase);
    },
    [search, matchCase],
  );

  const next = useCallback(() => setState((current) => step(current, 1)), []);
  const previous = useCallback(() => setState((current) => step(current, -1)), []);

  /**
   * Enter in the search box: a new query searches, and so does one that found
   * nothing; the same one moves on, waits for its answer, or, failed, is tried
   * again from the same place.
   */
  const submit = useCallback(
    (query: string, backwards: boolean) => {
      if (state.kind === 'found' && state.query === query && state.hits.length > 0) setState(step(state, backwards ? -1 : 1));
      else if (state.kind === 'searching' && state.query === query) return;
      else if (state.kind === 'failed' && state.query === query) search(query, matchCase);
      else start(query);
    },
    [state, start, search, matchCase],
  );

  const clear = useCallback(() => {
    place.current = null;
    latest.current++;
    setState(IDLE);
  }, []);

  /** What the search box holds now. Emptied, the matches go; anything else waits for Enter. */
  const type = useCallback(
    (text: string) => {
      setTyped(text);
      if (text === '') clear();
    },
    [clear],
  );

  /** "Match case" turned on or off: what is typed is searched again, near its current match; a word not searched yet, from its first. */
  const changeMatchCase = (matchCase: boolean) => {
    setMatchCase(matchCase);
    const searched = state.kind !== 'idle' && state.query === typed;
    place.current = searched ? (currentHit(state) ?? place.current) : null;
    if (typed) search(typed, matchCase);
  };

  /** Escape in the search box: gives up on a search still running; matches already found stay. */
  const leave = () => {
    if (state.kind === 'searching') clear();
  };

  return { state, typed, type, matchCase, changeMatchCase, submit, start, next, previous, leave, clear };
}

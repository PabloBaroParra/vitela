// The search and the author filter of the comments panel. Kept by the viewer,
// not by the panel: they are still there when the panel is opened again, as in
// the Linux shell, and go with the document. View only. Container logic only.

import { useCallback, useMemo, useState } from 'react';
import { authorsIn, keepPresent, narrow, offersAuthors, terms, type Author } from './commentFilter';
import type { CommentEntry } from './stops';

export interface CommentFilter {
  readonly query: string;
  /** The authors to choose from; empty when there is no choice to make. */
  readonly authors: readonly Author[];
  readonly picked: ReadonlySet<Author>;
  /** The comments left to list. */
  readonly shown: readonly CommentEntry[];
  /** Whether a query or an author may leave comments out. */
  readonly active: boolean;
  readonly onQuery: (query: string) => void;
  readonly onAuthor: (author: Author, on: boolean) => void;
  readonly onClear: () => void;
}

const NOBODY: ReadonlySet<Author> = new Set();

/** `ready`: `entries` are the document's, not the none there are while they load or once they failed. */
export function useCommentFilter(entries: readonly CommentEntry[], ready: boolean): CommentFilter {
  const [query, setQuery] = useState('');
  const [chosen, setChosen] = useState(NOBODY);
  const present = useMemo(() => authorsIn(entries), [entries]);
  const picked = ready ? keepPresent(chosen, present) : chosen;
  // For good: an author who comes back is not picked again.
  if (picked !== chosen) setChosen(picked);

  const onAuthor = useCallback((author: Author, on: boolean) => {
    setChosen((before) => {
      const after = new Set(before);
      if (on) after.add(author);
      else after.delete(author);
      return after;
    });
  }, []);
  const onClear = useCallback(() => {
    setQuery('');
    setChosen(NOBODY);
  }, []);
  return {
    query,
    authors: offersAuthors(present) ? present : [],
    picked,
    shown: useMemo(() => narrow(entries, query, picked), [entries, query, picked]),
    active: picked.size > 0 || terms(query).length > 0,
    onQuery: setQuery,
    onAuthor,
    onClear,
  };
}

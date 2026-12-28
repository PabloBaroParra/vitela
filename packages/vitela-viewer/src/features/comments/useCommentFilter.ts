// The search and the author filter of the comments panel. Kept by the viewer,
// not by the panel: they are still there when the panel is opened again, as in
// the Linux shell, and go with the document. View only. Container logic only.

import { useCallback, useDeferredValue, useMemo, useState } from 'react';
import { authorsIn, foundInReplies, keepPresent, narrow, offersAuthors, terms, type Author } from './commentFilter';
import type { CommentEntry } from './stops';

export interface CommentFilter {
  /** As typed. What follows is of one search, which may be a moment behind it. */
  readonly query: string;
  /** The authors to choose from; empty when there is no choice to make. */
  readonly authors: readonly Author[];
  readonly picked: ReadonlySet<Author>;
  /** The comments left to list. */
  readonly shown: readonly CommentEntry[];
  /** The keys of those with something of it in their replies. */
  readonly inReplies: ReadonlySet<string>;
  /** Names what is asked for: another one for another query or other authors. */
  readonly asked: string;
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
  // The list comes after the letter typed: a letter may unfold the replies of hundreds of comments.
  const sought = useDeferredValue(query);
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
  const shown = useMemo(() => narrow(entries, sought, picked), [entries, sought, picked]);
  return {
    query,
    authors: offersAuthors(present) ? present : [],
    picked,
    shown,
    inReplies: useMemo(() => foundInReplies(shown, sought, picked), [shown, sought, picked]),
    asked: JSON.stringify([terms(sought), [...picked]]),
    active: picked.size > 0 || terms(sought).length > 0,
    onQuery: setQuery,
    onAuthor,
    onClear,
  };
}

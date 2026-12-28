// Going to the search field, from the keys (`useFindKeys`) and from the
// selected text's "Find in document". Container logic only, no markup.

import { useRef } from 'react';
import { flushSync } from 'react-dom';
import type { WorkspaceScope } from '../document/editorScope';
import { selectedLine, selectionQuery } from './searchState';
import { useFindKeys } from './useFindKeys';
import type { Search } from './useSearch';

/** `selected`: the text selected in the document; `allowed`: whether its text can be searched. */
export function useFind(search: Search, selected: string | undefined, allowed: boolean, scope: WorkspaceScope) {
  const field = useRef<HTMLInputElement>(null);
  /** Goes to the field, with `text` in it if there is any, and selects what it holds. */
  const open = (text: string) => {
    // On screen before it is selected: a value that changes later drops the selection.
    if (text) flushSync(() => search.type(text));
    field.current?.focus();
    field.current?.select();
    // Safari shows the caret only: on a phone the row would still cut the field.
    field.current?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  };
  /** F3: on through the matches on screen, else a search for what is typed, else the field to type in. */
  const again = (backwards: boolean) => {
    const { state, typed } = search;
    if (state.kind === 'found' && state.hits.length > 0) (backwards ? search.previous : search.next)();
    else if (typed === '') open('');
    else if (state.kind !== 'searching') search.submit(typed, backwards);
  };
  useFindKeys(field, allowed ? (key) => (key === 'find' ? open(selectedLine(selected)) : again(key === 'previous')) : null, scope);

  /** "Find in document": searches for the selected text, from its first match. */
  const findSelected = () => {
    const query = selectionQuery(selected ?? '');
    if (!query) return;
    open(query);
    search.start(query);
  };
  return { field, findSelected };
}

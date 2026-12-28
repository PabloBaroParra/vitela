// Find in the document: the field, "Match case" inside it (so the bar grows no
// wider), the steps between matches and which of how many is the current one.
// Presentational.

import type { RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { isApplePlatform } from '../document/historyKeys';
import { findShortcut } from './findKeys';
import { summary } from './searchState';
import type { Search } from './useSearch';

interface SearchFieldProps {
  /** `false` when the document withholds its text. */
  readonly allowed: boolean;
  /** The id of the note that says why, then. */
  readonly blockedId?: string;
  readonly search: Search;
  readonly field?: RefObject<HTMLInputElement | null>;
  /** Escape: the focus goes back to the pages. */
  readonly onLeave?: () => void;
}

export function SearchField({ allowed, blockedId, search, field, onLeave }: SearchFieldProps) {
  const t = useT();
  const { state, typed, matchCase } = search;
  const canStep = state.kind === 'found' && state.hits.length > 0;
  const shortcut = findShortcut(isApplePlatform());
  return (
    <form
      className="text-toolbar__search"
      role="search"
      onSubmit={(event) => {
        event.preventDefault();
        search.submit(typed, false);
      }}
    >
      <span className="text-toolbar__field">
        <input
          ref={field}
          type="search"
          aria-label={t('text.find')}
          aria-keyshortcuts={shortcut.aria}
          title={`${t('text.find')} (${shortcut.shown})`}
          placeholder={t('text.findPlaceholder')}
          value={typed}
          disabled={!allowed}
          aria-describedby={allowed ? undefined : blockedId}
          onChange={(event) => search.type(event.target.value)}
          onKeyDown={(event) => {
            // The keys of a composition are the input method's.
            if (event.nativeEvent.isComposing) return;
            if (event.key === 'Enter' && event.shiftKey) {
              event.preventDefault();
              search.submit(typed, true);
            } else if (event.key === 'Escape') {
              // Before the browser empties the field, as Chromium does.
              event.preventDefault();
              search.leave();
              onLeave?.();
            }
          }}
        />
        <button
          type="button"
          className="text-toolbar__case"
          aria-label={t('text.matchCase')}
          title={t('text.matchCase')}
          aria-pressed={matchCase}
          disabled={!allowed}
          onClick={() => search.changeMatchCase(!matchCase)}
        >
          <span aria-hidden="true">Aa</span>
        </button>
      </span>
      <button
        type="button"
        onClick={search.previous}
        disabled={!canStep}
        aria-label={t('text.previousMatch')}
        aria-keyshortcuts="Shift+F3"
        title={t('text.previousMatch')}
      >
        <Icon name="move-up" />
      </button>
      <button type="button" onClick={search.next} disabled={!canStep} aria-label={t('text.nextMatch')} aria-keyshortcuts="F3" title={t('text.nextMatch')}>
        <Icon name="move-down" />
      </button>
      <output className="text-toolbar__result" aria-label={t('text.results')} aria-live="polite">
        {summary(state, t)}
      </output>
    </form>
  );
}

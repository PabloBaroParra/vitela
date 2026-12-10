// The viewer's text toolbar: find in the document, step between matches,
// copy the selection and mark it up (Highlight, Underline, Strikeout) — or,
// for a document that withholds its text or forbids annotations, why that is
// not available. Presentational apart from the query being typed.
//
// The markup buttons are `aria-disabled`, not `disabled`: a button that turns
// disabled under the keyboard focus (the selection is dropped once marked)
// would drop the focus to the page.

import { useId, useState } from 'react';
import type { MarkupKind } from '@vitela/core';
import type { en } from '../../i18n/messages/text';
import { useT } from '../../i18n/LocaleContext';
import type { SearchState } from '../search/searchState';
import { summary } from '../search/searchState';
import type { CopyStatus } from './useCopy';
import { Icon } from '../../ui/Icon';

interface TextToolbarProps {
  /** `false` when the document withholds its text: everything is disabled. */
  readonly allowed: boolean;
  readonly search: SearchState;
  /** Enter (or Shift+Enter, `backwards`) in the box. */
  readonly onSubmit: (query: string, backwards: boolean) => void;
  readonly onNext: () => void;
  readonly onPrevious: () => void;
  readonly onClear: () => void;
  readonly canCopy: boolean;
  readonly onCopy: () => void;
  readonly copyStatus: CopyStatus;
  readonly markup: MarkupControls;
  /**
   * Which half to draw (default both): the search and Copy (the slim toolbar
   * above the pages, every mode), or the markup buttons (Annotate's panel).
   */
  readonly part?: 'all' | 'search' | 'markup';
}

/** The markup actions over the text selection. */
export interface MarkupControls {
  /** `false` when the document forbids annotations: the buttons say why. */
  readonly allowed: boolean;
  /** There is a selection to mark and no edit, undo or redo is still running. */
  readonly canMark: boolean;
  readonly onMark: (kind: MarkupKind) => void;
}

type TextMessage = keyof typeof en;

const MARKUP: readonly { readonly kind: MarkupKind; readonly label: TextMessage }[] = [
  { kind: 'highlight', label: 'text.highlight' },
  { kind: 'underline', label: 'text.underline' },
  { kind: 'strikeout', label: 'text.strikeout' },
];

const COPY_STATUS: Record<CopyStatus, TextMessage | null> = {
  idle: null,
  copied: 'text.copied',
  failed: 'text.copyFailed',
};

export function TextToolbar(props: TextToolbarProps) {
  const { allowed, search, onSubmit, onNext, onPrevious, onClear, canCopy, onCopy, copyStatus, markup, part = 'all' } = props;
  const t = useT();
  const [query, setQuery] = useState('');
  const copyStatusKey = COPY_STATUS[copyStatus];
  const blockedId = useId();
  const markupBlockedId = useId();
  const canMark = allowed && markup.allowed && markup.canMark;
  const canStep = search.kind === 'found' && search.hits.length > 0;

  const markupButtons = MARKUP.map(({ kind, label }) => (
    <button
      key={kind}
      type="button"
      className={`markup-button markup-button--${kind}`}
      aria-disabled={!canMark}
      aria-describedby={markup.allowed ? undefined : markupBlockedId}
      onClick={canMark ? () => markup.onMark(kind) : undefined}
    >
      {t(label)}
    </button>
  ));
  const markupBlocked = !markup.allowed && (
    <p id={markupBlockedId} className="text-toolbar__blocked" role="note">
      {t('text.markupBlocked')}
    </p>
  );
  if (part === 'markup') {
    return (
      <div className="viewer-toolbar text-toolbar text-toolbar--markup" role="toolbar" aria-label={t('text.markupGroup')}>
        {markupButtons}
        {markupBlocked}
      </div>
    );
  }

  return (
    <div className="viewer-toolbar text-toolbar" role="toolbar" aria-label={t('text.toolbar')}>
      <form
        className="text-toolbar__search"
        role="search"
        onSubmit={(event) => {
          event.preventDefault();
          onSubmit(query, false);
        }}
      >
        <input
          type="search"
          aria-label={t('text.find')}
          placeholder={t('text.findPlaceholder')}
          value={query}
          disabled={!allowed}
          aria-describedby={allowed ? undefined : blockedId}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && event.shiftKey) {
              event.preventDefault();
              onSubmit(query, true);
            } else if (event.key === 'Escape') {
              setQuery('');
              onClear();
            }
          }}
        />
        <button type="button" onClick={onPrevious} disabled={!canStep} aria-label={t('text.previousMatch')} title={t('text.previousMatch')}>
          <Icon name="move-up" />
        </button>
        <button type="button" onClick={onNext} disabled={!canStep} aria-label={t('text.nextMatch')} title={t('text.nextMatch')}>
          <Icon name="move-down" />
        </button>
        <output className="text-toolbar__result" aria-label={t('text.results')} aria-live="polite">
          {summary(search, t)}
        </output>
      </form>
      <button type="button" onClick={onCopy} disabled={!allowed || !canCopy}>
        {t('text.copy')}
      </button>
      <span className="text-toolbar__copied" aria-live="polite">
        {copyStatusKey && t(copyStatusKey)}
      </span>
      {part === 'all' && (
        <span className="text-toolbar__markup" role="group" aria-label={t('text.markupGroup')}>
          {markupButtons}
        </span>
      )}
      {!allowed && (
        <p id={blockedId} className="text-toolbar__blocked" role="note">
          {t('text.textBlocked')}
        </p>
      )}
      {part === 'all' && markupBlocked}
    </div>
  );
}

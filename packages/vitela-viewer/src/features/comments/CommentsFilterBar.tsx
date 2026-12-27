// Over the list of comments: the search, the authors to filter by when there
// are several, how many comments that leaves, and the button that clears it
// all. Presentational.

import { useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { useKeepFocus } from '../annotations/useKeepFocus';
import type { Author } from './commentFilter';
import type { CommentFilter } from './useCommentFilter';

interface CommentsFilterBarProps {
  readonly filter: CommentFilter;
  /** How many comments the document has. */
  readonly total: number;
  /** A control that had the focus went away. */
  readonly onFocusLost: () => void;
}

export function CommentsFilterBar({ filter, total, onFocusLost }: CommentsFilterBarProps) {
  const t = useT();
  const bar = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  useKeepFocus(bar, onFocusLost);
  const { query, authors, picked, shown, active, onQuery, onAuthor, onClear } = filter;
  return (
    <div ref={bar} className="comments-filter" role="search" aria-label={t('comments.search')}>
      <input
        ref={search}
        type="search"
        className="comments-filter__search"
        aria-label={t('comments.search')}
        placeholder={t('comments.search')}
        value={query}
        onChange={(event) => onQuery(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape') return;
          // The one that ends a composition is the input method's.
          if (event.nativeEvent.isComposing) event.stopPropagation();
          else if (query !== '') {
            event.preventDefault();
            onQuery('');
          }
        }}
      />
      {authors.length > 0 && <Authors authors={authors} picked={picked} onAuthor={onAuthor} onFocusLost={onFocusLost} />}
      <div className="comments-filter__result">
        {/* Always there: a live region is only heard when its text changes. */}
        <p className="comments-filter__count" role="status">
          {active ? t('comments.shownCount', { shown: shown.length, count: total }) : ''}
        </p>
        {active && (
          <Clear
            onClear={() => {
              onClear();
              search.current?.focus({ preventScroll: true });
            }}
            onFocusLost={onFocusLost}
          />
        )}
      </div>
    </div>
  );
}

interface AuthorsProps extends Pick<CommentFilter, 'authors' | 'picked' | 'onAuthor'> {
  readonly onFocusLost: () => void;
}

function Authors({ authors, picked, onAuthor, onFocusLost }: AuthorsProps) {
  const t = useT();
  const block = useRef<HTMLDetailsElement>(null);
  useKeepFocus(block, onFocusLost);
  return (
    <details ref={block} className="comments-filter__authors">
      <summary>{picked.size > 0 ? t('comments.authorsPicked', { picked: picked.size }) : t('comments.authors')}</summary>
      <div className="comments-filter__options" role="group" aria-label={t('comments.authors')}>
        {authors.map((author) => (
          <AuthorOption
            key={author === null ? 'none' : `by:${author}`}
            author={author}
            on={picked.has(author)}
            onAuthor={onAuthor}
            onFocusLost={onFocusLost}
          />
        ))}
      </div>
    </details>
  );
}

interface AuthorOptionProps extends Pick<AuthorsProps, 'onAuthor' | 'onFocusLost'> {
  readonly author: Author;
  readonly on: boolean;
}

function AuthorOption({ author, on, onAuthor, onFocusLost }: AuthorOptionProps) {
  const t = useT();
  const option = useRef<HTMLLabelElement>(null);
  useKeepFocus(option, onFocusLost);
  return (
    <label ref={option} className="comments-filter__author">
      <input type="checkbox" checked={on} onChange={(event) => onAuthor(author, event.target.checked)} />
      <span>{author ?? t('comments.noAuthor')}</span>
    </label>
  );
}

function Clear({ onClear, onFocusLost }: { readonly onClear: () => void; readonly onFocusLost: () => void }) {
  const t = useT();
  const button = useRef<HTMLButtonElement>(null);
  useKeepFocus(button, onFocusLost);
  return (
    <button ref={button} type="button" className="comments-filter__clear" aria-label={t('comments.clearFilterLabel')} onClick={focusing(onClear)}>
      {t('comments.clearFilter')}
    </button>
  );
}

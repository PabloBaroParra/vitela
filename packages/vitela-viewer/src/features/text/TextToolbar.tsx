// The viewer's text toolbar: find in the document, step between matches,
// copy the selection and mark it up (Highlight, Underline, Strikeout) — or,
// for a document that withholds its text or forbids annotations, why that is
// not available. Presentational.

import { useId, type RefObject } from 'react';
import type { en } from '../../i18n/messages/text';
import { useT } from '../../i18n/LocaleContext';
import { SearchField } from '../search/SearchField';
import type { Search } from '../search/useSearch';
import { MarkupButtons, type MarkupControls } from './MarkupButtons';
import type { CopyStatus } from './useCopy';

interface TextToolbarProps {
  /** `false` when the document withholds its text: everything is disabled. */
  readonly allowed: boolean;
  readonly search: Search;
  readonly searchField?: RefObject<HTMLInputElement | null>;
  /** Escape in the search field. */
  readonly onLeaveSearch?: () => void;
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

type TextMessage = keyof typeof en;

const COPY_STATUS: Record<CopyStatus, TextMessage | null> = {
  idle: null,
  copied: 'text.copied',
  failed: 'text.copyFailed',
};

export function TextToolbar(props: TextToolbarProps) {
  const { allowed, search, searchField, onLeaveSearch, canCopy, onCopy, copyStatus, markup, part = 'all' } = props;
  const t = useT();
  const copyStatusKey = COPY_STATUS[copyStatus];
  const blockedId = useId();
  const markupBlockedId = useId();
  const canMark = allowed && markup.allowed && markup.canMark;

  const markupButtons = (
    <MarkupButtons enabled={canMark} onMark={markup.onMark} describedBy={markup.allowed ? undefined : markupBlockedId} />
  );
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
      <SearchField allowed={allowed} blockedId={blockedId} search={search} field={searchField} onLeave={onLeaveSearch} />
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

// The comments of the document by page: those the file carries and the
// session's notes, or those the search and the author filter leave. Each one
// has its status and its replies (`CommentReplies`), and can be gone to,
// read, answered and changed (`CommentControls`). All of them, or the ones listed, can be exported
// as a summary (`useCommentExport`).
// Presentational.

import { useId, useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { MenuButton } from '../../ui/MenuButton';
import { focusing } from '../annotations/focusing';
import { useKeepFocus } from '../annotations/useKeepFocus';
import { CommentControls } from './CommentControls';
import { CommentReplies } from './CommentReplies';
import { CommentsFilterBar } from './CommentsFilterBar';
import { excerpt } from './commentText';
import { CommentByline, CommentText } from './CommentWords';
import type { ReadableNote } from './NoteDialog';
import type { CommentEntry } from './stops';
import type { SummaryFormat } from './summary';
import type { CommentActions } from './useCommentActions';
import type { CommentFilter } from './useCommentFilter';
import type { CommentsState } from './useComments';

/** Export summary, as the panel offers it. */
export interface CommentsExport {
  /** The document lets its text out (its comments are text too). */
  readonly allowed: boolean;
  /** One is running. */
  readonly busy: boolean;
  readonly onExport: (format: SummaryFormat) => void;
}

interface CommentsPanelProps {
  readonly id: string;
  readonly state: CommentsState;
  /** Every comment there is. */
  readonly entries: readonly CommentEntry[];
  /** What of them to list. */
  readonly filter: CommentFilter;
  /** The one Previous/Next is on. */
  readonly currentKey: string | null;
  readonly onGo: (key: string) => void;
  readonly onRead: (note: ReadableNote) => void;
  readonly onRetry: () => void;
  readonly onClose: () => void;
  /** Not offered without it. */
  readonly summary?: CommentsExport;
  /** Reading only without it. */
  readonly actions?: CommentActions;
}

export function CommentsPanel({ id, state, entries, filter, currentKey, onGo, onRead, onRetry, onClose, summary, actions }: CommentsPanelProps) {
  const t = useT();
  const panel = useRef<HTMLElement>(null);
  const whyId = useId();
  const focusPanel = () => panel.current?.focus({ preventScroll: true });
  /** `row` goes, with the focus in it: the next one takes it, else the one before. */
  const focusNear = (row: HTMLElement) => {
    const rows = [...(panel.current?.querySelectorAll<HTMLElement>('.comment-row__go') ?? [])];
    const at = rows.findIndex((go) => row.contains(go));
    const near = rows[at + 1] ?? rows[at - 1];
    if (near) near.focus();
    else focusPanel();
  };
  return (
    <aside
      ref={panel}
      id={id}
      className="comments-panel"
      aria-label={t('comments.panel')}
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || event.defaultPrevented) return;
        event.preventDefault();
        onClose();
      }}
    >
      <div className="comments-panel__head">
        <h2 className="comments-panel__title">{t('comments.panel')}</h2>
        <div className="comments-panel__actions">
          {summary && <ExportMenu summary={summary} empty={entries.length === 0} whyId={whyId} />}
          <button type="button" aria-label={t('comments.close')} onClick={onClose}>
            ×
          </button>
        </div>
      </div>
      {summary && !summary.allowed && (
        <p id={whyId} className="comments-panel__note">
          {t('comments.exportForbidden')}
        </p>
      )}
      {/* For assistive technology: the list itself says it is loading, failed or empty. */}
      {summary?.allowed && entries.length === 0 && (
        <span id={whyId} className="visually-hidden">
          {t(NOTHING_YET[state.status])}
        </span>
      )}
      {state.status === 'loading' && (
        <p className="comments-panel__note" role="status">
          {t('comments.loading')}
        </p>
      )}
      {state.status === 'failed' && <Failure message={state.message} onRetry={onRetry} onFocusLost={focusPanel} />}
      {state.status === 'ready' && entries.length === 0 && <p className="comments-panel__note">{t('comments.none')}</p>}
      {actions && !actions.allowed && entries.length > 0 && (
        <p className="comments-panel__note" role="note">
          {t('comments.notAllowed')}
        </p>
      )}
      {entries.length > 0 && <CommentsFilterBar filter={filter} total={entries.length} onFocusLost={focusPanel} />}
      {entries.length > 0 && filter.shown.length === 0 && <p className="comments-panel__note">{t('comments.noMatch')}</p>}
      {byPage(filter.shown).map(([pageIndex, onPage]) => (
        <section key={pageIndex}>
          <h3 className="comments-panel__page">{t('comments.page', { page: pageIndex + 1 })}</h3>
          <ul className="comments-panel__list">
            {onPage.map((entry) => (
              <Row
                key={entry.key}
                entry={entry}
                current={entry.key === currentKey}
                found={filter.inReplies.has(entry.key) ? filter.asked : ''}
                onGo={onGo}
                onRead={onRead}
                actions={actions}
                onGone={focusNear}
                onFocusLost={focusPanel}
              />
            ))}
          </ul>
        </section>
      ))}
    </aside>
  );
}

/** Why there is nothing to export, by how reading the comments went. */
const NOTHING_YET = {
  loading: 'comments.exportLoading',
  failed: 'comments.exportUnread',
  ready: 'comments.exportNone',
} as const;

interface ExportMenuProps {
  readonly summary: CommentsExport;
  readonly empty: boolean;
  /** What says why it is off, when something does. */
  readonly whyId: string;
}

function ExportMenu({ summary: { allowed, busy, onExport }, empty, whyId }: ExportMenuProps) {
  const t = useT();
  const refused = !allowed || empty;
  return (
    <MenuButton
      label={t('comments.export')}
      icon={<Icon name="save" />}
      className="comments-panel__export"
      disabled={refused || busy}
      describedBy={refused ? whyId : undefined}
      tools={[
        { label: t('comments.exportMarkdown'), onSelect: () => onExport('markdown') },
        { label: t('comments.exportCsv'), onSelect: () => onExport('csv') },
      ]}
    />
  );
}

interface RowProps extends Pick<CommentsPanelProps, 'onGo' | 'onRead' | 'actions'> {
  readonly entry: CommentEntry;
  readonly current: boolean;
  /** What was asked for and found in its replies; empty when nothing was. */
  readonly found: string;
  /** The row went away while it had the focus. */
  readonly onGone: (row: HTMLElement) => void;
  readonly onFocusLost: () => void;
}

/** The message that names each status. */
const STATUSES = {
  Accepted: 'comments.statusAccepted',
  Rejected: 'comments.statusRejected',
  Completed: 'comments.statusCompleted',
} as const;

function Row({ entry, current, found, onGo, onRead, actions, onGone, onFocusLost }: RowProps) {
  const { key, id, comment } = entry;
  const t = useT();
  const row = useRef<HTMLLIElement>(null);
  useKeepFocus(row, onGone);
  const start = excerpt(comment.contents);
  const replied = id !== null && actions?.replied?.id === id ? `replied ${actions.replied.times}` : '';
  return (
    <li ref={row} className="comment-row comment-row--thread">
      <button type="button" className="comment-row__go" aria-current={current || undefined} onClick={focusing(() => onGo(key))}>
        <CommentText contents={comment.contents} className="comment-row__text" />
        <CommentByline comment={comment} className="comment-row__byline" />
        {comment.status && <span className="comment-row__status">{t(STATUSES[comment.status])}</span>}
      </button>
      <button
        type="button"
        className="comment-row__read"
        aria-label={t('comments.readNoteLabel', { page: comment.pageIndex + 1, excerpt: start })}
        onClick={focusing(() => onRead(comment))}
      >
        {t('comments.readNote')}
      </button>
      {actions && <CommentControls entry={entry} actions={actions} />}
      {comment.replies.length > 0 && (
        <CommentReplies
          replies={comment.replies}
          excerpt={start}
          unfoldedBy={`${current ? 'current' : ''}${found}${replied}`}
          onFocusLost={onFocusLost}
        />
      )}
    </li>
  );
}

interface FailureProps {
  readonly message: string;
  readonly onRetry: () => void;
  readonly onFocusLost: () => void;
}

function Failure({ message, onRetry, onFocusLost }: FailureProps) {
  const t = useT();
  const block = useRef<HTMLDivElement>(null);
  useKeepFocus(block, onFocusLost);
  return (
    <div ref={block} className="comments-panel__note">
      <p className="comments-panel__error" role="alert">{t('comments.failed', { reason: message })}</p>
      <button type="button" onClick={focusing(onRetry)}>
        {t('comments.retry')}
      </button>
    </div>
  );
}

/** The entries of each page, in the order they come (the core's: by page). */
function byPage(entries: readonly CommentEntry[]): [number, CommentEntry[]][] {
  const pages = new Map<number, CommentEntry[]>();
  for (const entry of entries) {
    const list = pages.get(entry.comment.pageIndex);
    if (list) list.push(entry);
    else pages.set(entry.comment.pageIndex, [entry]);
  }
  return [...pages];
}

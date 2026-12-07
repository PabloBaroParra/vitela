// The home page's Recent list (T-272): one row per file, opened again with
// a click, removed from the list (only the list) with its × button. Hidden
// while the list is empty. A click that cannot open the file says why on
// its row (gone, refused, unreadable), where its × removes it.

import { useCallback, useState, useSyncExternalStore } from 'react';
import { useLocale, type FileStamp, type Locale } from '@vitela/viewer';
import { useAppT, type AppT } from '../../i18n/catalog';
import type { RecentEntry, RecentHandle, Recents } from './recents';
import { reopen, type Reopened } from './reopen';

interface RecentDocumentsProps {
  readonly recents: Recents;
  /** Opens the file as a picked one: the handle saves back over it, the stamp is the changed-on-disk baseline. */
  readonly onOpen: (file: File, handle: RecentHandle, stamp: FileStamp) => void;
  /** While documents cannot be opened (the engine is still loading). */
  readonly disabled?: boolean;
  /** The clock "today" and "yesterday" are told by. */
  readonly now?: () => number;
}

type Problem = Exclude<Reopened, { kind: 'opened' }>;

const DAY = 24 * 60 * 60 * 1000;

const startOfDay = (time: number) => {
  const date = new Date(time);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
};

/** "Opened today, 10:24", "Opened yesterday, 18:02" or "Opened 3 Dec 2026", in the page's language. */
export function openedLabel(openedAt: number, now: number, locale: Locale, t: AppT): string {
  const today = startOfDay(now);
  const time = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(openedAt);
  if (openedAt >= today) return t('recent.openedToday', { time });
  if (openedAt >= startOfDay(today - DAY / 2)) return t('recent.openedYesterday', { time });
  return t('recent.openedOn', { date: new Intl.DateTimeFormat(locale, { dateStyle: 'medium' }).format(openedAt) });
}

function problemText(problem: Problem, name: string, t: AppT): string {
  switch (problem.kind) {
    case 'missing':
      return t('recent.missing', { name });
    case 'denied':
      return t('recent.denied', { name });
    case 'unreadable':
      return t('recent.unreadable', { name, reason: problem.reason });
  }
}

export function RecentDocuments({ recents, onOpen, disabled = false, now = Date.now }: RecentDocumentsProps) {
  const t = useAppT();
  const locale = useLocale();
  const entries = useSyncExternalStore(recents.subscribe, recents.entries);
  const [problems, setProblems] = useState<ReadonlyMap<string, Problem>>(new Map());
  const setProblem = useCallback((id: string, problem: Problem | null) => {
    setProblems((current) => {
      const next = new Map(current);
      if (problem) next.set(id, problem);
      else next.delete(id);
      return next;
    });
  }, []);

  const open = useCallback(
    async (entry: RecentEntry) => {
      setProblem(entry.id, null);
      // Asked here, in the click: the browser's permission prompt needs the user's gesture.
      const reopened = await reopen(entry.handle);
      if (reopened.kind === 'opened') onOpen(reopened.file, entry.handle, reopened.stamp);
      else setProblem(entry.id, reopened);
    },
    [onOpen, setProblem],
  );

  if (!entries || entries.length === 0) return null;
  const today = now();
  return (
    <section className="recent-section" aria-labelledby="recent-title">
      <div className="recent-section__head">
        <h2 id="recent-title" className="section-title">
          {t('recent.title')}
        </h2>
        <button type="button" className="recent-section__clear" onClick={() => void recents.clear()}>
          {t('recent.clear')}
        </button>
      </div>
      <p className="section-lead">{t('recent.lead')}</p>
      <ul className="recent-list" aria-labelledby="recent-title">
        {entries.map((entry) => {
          const problem = problems.get(entry.id);
          const problemId = `recent-problem-${entry.id}`;
          return (
            <li key={entry.id} className="recent-item">
              <button
                type="button"
                className="recent-item__open"
                aria-label={t('recent.open', { name: entry.name })}
                aria-describedby={problem ? problemId : undefined}
                disabled={disabled}
                onClick={() => void open(entry)}
              >
                <PdfIcon />
                <span className="recent-item__text">
                  <span className="recent-item__name">{entry.name}</span>
                  <span className="recent-item__meta">
                    {t('recent.pages', { count: entry.pageCount })} · {openedLabel(entry.openedAt, today, locale, t)}
                  </span>
                </span>
              </button>
              <button
                type="button"
                className="recent-item__remove"
                aria-label={t('recent.remove', { name: entry.name })}
                title={t('recent.remove', { name: entry.name })}
                onClick={() => void recents.forget(entry.id)}
              >
                <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
                  <path d="M6 6l12 12M18 6L6 18" />
                </svg>
              </button>
              {problem && (
                <p id={problemId} className="recent-item__problem" role="status">
                  {problemText(problem, entry.name, t)}
                </p>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function PdfIcon() {
  return (
    <svg className="recent-item__icon" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
      <path d="M14 3v5h5" />
    </svg>
  );
}

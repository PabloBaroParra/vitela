// The home page's "Recover unsaved work" section (T-275): one row per copy a
// window left behind when it closed unexpectedly (a crash, or the page closed
// with unsaved edits), read once when the page starts. Recover opens the copy
// in a tab with its changes unsaved; Discard deletes it. Nothing opens without
// the user's click. Hidden while there is nothing to recover.

import { useCallback, useEffect, useState } from 'react';
import { useLocale, type Locale } from '@vitela/viewer';
import { useAppT, type AppT } from '../../i18n/catalog';
import type { ClaimedCopy, RecoveryOffers } from './autosave';
import type { RecoveryMeta } from './recoveryStore';

interface RecoverySectionProps {
  readonly offers: RecoveryOffers;
  /** Opens a claimed copy in a tab. */
  readonly onRecover: (copy: ClaimedCopy) => void;
  /** While documents cannot be opened (the engine is still loading). */
  readonly disabled?: boolean;
  /** The clock "today" and "yesterday" are told by. */
  readonly now?: () => number;
}

const DAY = 24 * 60 * 60 * 1000;

const startOfDay = (time: number) => {
  const date = new Date(time);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
};

/** "Copy saved today, 10:24", "… yesterday, 18:02" or "… 3 Dec 2026", in the page's language. */
export function savedLabel(savedAt: number, now: number, locale: Locale, t: AppT): string {
  const today = startOfDay(now);
  const time = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(savedAt);
  if (savedAt >= today) return t('recovery.savedToday', { time });
  if (savedAt >= startOfDay(today - DAY / 2)) return t('recovery.savedYesterday', { time });
  return t('recovery.savedOn', { date: new Intl.DateTimeFormat(locale, { dateStyle: 'medium' }).format(savedAt) });
}

export function RecoverySection({ offers, onRecover, disabled = false, now = Date.now }: RecoverySectionProps) {
  const t = useAppT();
  const locale = useLocale();
  const [entries, setEntries] = useState<readonly RecoveryMeta[] | null>(null);
  /** Rows whose copy could not be read. */
  const [unreadable, setUnreadable] = useState<ReadonlySet<string>>(new Set());
  /** What happened to a copy that left the list without opening. */
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    void offers.list().then((listed) => current && setEntries(listed));
    return () => {
      current = false;
    };
  }, [offers]);

  const without = useCallback((id: string) => setEntries((list) => list?.filter((entry) => entry.id !== id) ?? null), []);
  const markUnreadable = useCallback((id: string, failed: boolean) => {
    setUnreadable((current) => {
      const next = new Set(current);
      if (failed) next.add(id);
      else next.delete(id);
      return next;
    });
  }, []);

  const recover = useCallback(
    async (entry: RecoveryMeta) => {
      markUnreadable(entry.id, false);
      setNotice(null);
      let claimed: ClaimedCopy | null;
      try {
        claimed = await offers.claim(entry.id);
      } catch {
        markUnreadable(entry.id, true);
        return;
      }
      without(entry.id);
      if (claimed) onRecover(claimed);
      else setNotice(t('recovery.taken', { name: entry.name }));
    },
    [offers, onRecover, without, markUnreadable, t],
  );
  const discard = useCallback(
    async (entry: RecoveryMeta) => {
      setNotice(null);
      await offers.discard(entry.id).catch(() => {});
      without(entry.id);
    },
    [offers, without],
  );

  if (!entries || (entries.length === 0 && notice === null)) return null;
  const today = now();
  return (
    <section className="recent-section recovery-section" aria-labelledby="recovery-title">
      <div className="recent-section__head">
        <h2 id="recovery-title" className="section-title">
          {t('recovery.title')}
        </h2>
      </div>
      <p className="section-lead">{t('recovery.lead')}</p>
      {notice && (
        <p className="recovery-section__notice" role="status">
          {notice}
        </p>
      )}
      {entries.length > 0 && (
        <ul className="recent-list" aria-labelledby="recovery-title">
          {entries.map((entry) => {
            const problemId = `recovery-problem-${entry.id}`;
            const failed = unreadable.has(entry.id);
            return (
              <li key={entry.id} className="recent-item recovery-item">
                <span className="recovery-item__text">
                  <span className="recent-item__name">{entry.name}</span>
                  <span className="recent-item__meta">
                    {t('recovery.pages', { count: entry.pageCount })} · {savedLabel(entry.savedAt, today, locale, t)}
                  </span>
                </span>
                <span className="recovery-item__actions">
                  <button
                    type="button"
                    className="recovery-item__recover"
                    aria-label={t('recovery.recoverName', { name: entry.name })}
                    aria-describedby={failed ? problemId : undefined}
                    disabled={disabled}
                    onClick={() => void recover(entry)}
                  >
                    {t('recovery.recover')}
                  </button>
                  <button
                    type="button"
                    className="recovery-item__discard"
                    aria-label={t('recovery.discardName', { name: entry.name })}
                    onClick={() => void discard(entry)}
                  >
                    {t('recovery.discard')}
                  </button>
                </span>
                {failed && (
                  <p id={problemId} className="recent-item__problem" role="status">
                    {t('recovery.unreadable', { name: entry.name })}
                  </p>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

// What the last Export summary did, and the question it asks when the panel
// hides some comments. Opened from the comments panel; it sits in the
// workspace bar with the other tools' status lines. Presentational: the state
// lives in `useCommentExport`, owned by the workspace.

import { useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { StatusLine } from '../../ui/StatusLine';
import { ModalShell } from '../annotations/ModalShell';
import type { CommentExportSession } from './useCommentExport';

export function CommentExportControls({ session }: { readonly session: CommentExportSession }) {
  const { activity, answer, cancel } = session;
  const t = useT();
  switch (activity.kind) {
    case 'exporting':
      return <StatusLine>{t('comments.exporting')}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('comments.exportFailed', { reason: activity.message })}</StatusLine>;
    case 'done':
      return <StatusLine>{activity.message}</StatusLine>;
    case 'asking':
      return (
        <ScopeDialog
          shown={activity.shown.length}
          total={activity.all.length}
          replies={activity.all.some(({ replies }) => replies.length > 0)}
          onAnswer={answer}
          onCancel={cancel}
        />
      );
    default:
      return null;
  }
}

interface ScopeDialogProps {
  readonly shown: number;
  readonly total: number;
  /** Some comment has replies, which the panel counts on their own and this does not. */
  readonly replies: boolean;
  readonly onAnswer: (which: 'all' | 'shown') => void;
  readonly onCancel: () => void;
}

/** "Export which comments?": Enter takes the shown ones, or all of them when none is shown. */
function ScopeDialog({ shown, total, replies, onAnswer, onCancel }: ScopeDialogProps) {
  const t = useT();
  const preferred = useRef<HTMLButtonElement>(null);
  const all = t('comments.exportScopeAll', { count: total });
  return (
    <ModalShell title={t('comments.exportScopeTitle')} className="comment-export-dialog" field={preferred} onCancel={onCancel}>
      {(heading) => (
        <>
          {heading}
          <p>{t('comments.exportScopeDetail', { shown, count: total })}</p>
          {replies && <p className="comment-export-dialog__hint">{t('comments.exportScopeReplies')}</p>}
          <div className="dialog__actions">
            <button type="button" onClick={onCancel}>
              {t('common.cancel')}
            </button>
            {shown > 0 ? (
              <>
                <button type="button" onClick={() => onAnswer('all')}>
                  {all}
                </button>
                <button ref={preferred} type="button" className="button--primary" onClick={() => onAnswer('shown')}>
                  {t('comments.exportScopeShown', { shown })}
                </button>
              </>
            ) : (
              <button ref={preferred} type="button" className="button--primary" onClick={() => onAnswer('all')}>
                {all}
              </button>
            )}
          </div>
        </>
      )}
    </ModalShell>
  );
}

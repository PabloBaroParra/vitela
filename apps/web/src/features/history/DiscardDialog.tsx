// Asks before Back (or the header's way home, or a document tab's close
// button) closes a document with unsaved edits: keep editing, or discard them. The editor's warning dialog: a modal
// <dialog> that keeps focus inside it; Escape keeps editing, as does the
// focused default button. Presentational: it reports the answer.

import { WarningDialog } from '@vitela/viewer';
import { useAppT } from '../../i18n/catalog';

interface DiscardDialogProps {
  readonly onKeep: () => void;
  readonly onDiscard: () => void;
  /** What happens to the edits; default: Back's "Leaving it will discard them". */
  readonly body?: string;
}

export function DiscardDialog({ onKeep, onDiscard, body }: DiscardDialogProps) {
  const t = useAppT();
  return (
    <WarningDialog
      icon={<DiscardIcon />}
      title={t('history.discardTitle')}
      onCancel={onKeep}
      actions={
        <>
          {/* Keep editing takes the focus: the safe answer is the default one. */}
          <button type="button" autoFocus onClick={onKeep}>
            {t('history.keepEditing')}
          </button>
          <button type="button" className="button--primary" onClick={onDiscard}>
            {t('history.discard')}
          </button>
        </>
      }
    >
      <p>{body ?? t('history.discardBody')}</p>
      <p className="dialog__hint">{t('history.discardHint')}</p>
    </WarningDialog>
  );
}

function DiscardIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.75">
      <path d="M6 3h8l4 4v14H6V3Z" strokeLinejoin="round" />
      <path d="M14 3v4h4" strokeLinejoin="round" />
      <path d="M12 11v4" strokeLinecap="round" />
      <circle cx="12" cy="17.8" r="0.6" fill="currentColor" />
    </svg>
  );
}

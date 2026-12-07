// Asks what to do when the opened file was changed by someone else since the
// document was opened: cancel, save a copy (a download; the file is never
// touched), or overwrite it. Presentational: it reports the answer.

import { useT } from '../../i18n/LocaleContext';
import { WarningDialog } from './WarningDialog';

interface ChangedOnDiskDialogProps {
  /** Replace the file on disk, losing the change made behind our back. */
  readonly onOverwrite: () => void;
  /** Download a copy; the file on disk is left as it is. */
  readonly onSaveCopy: () => void;
  readonly onCancel: () => void;
}

export function ChangedOnDiskDialog({ onOverwrite, onSaveCopy, onCancel }: ChangedOnDiskDialogProps) {
  const t = useT();
  return (
    <WarningDialog
      icon={<ChangedFileIcon />}
      title={t('save.changedTitle')}
      onCancel={onCancel}
      actions={
        <>
          {/* Cancel takes the focus: the safe answer is the default one. */}
          <button type="button" autoFocus onClick={onCancel}>
            {t('common.cancel')}
          </button>
          <button type="button" onClick={onSaveCopy}>
            {t('save.saveCopy')}
          </button>
          <button type="button" className="button--primary" onClick={onOverwrite}>
            {t('save.overwrite')}
          </button>
        </>
      }
    >
      <p>{t('save.changedBody')}</p>
      <p className="dialog__hint">{t('save.changedHint')}</p>
    </WarningDialog>
  );
}

function ChangedFileIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.75">
      <path d="M6 3h8l4 4v14H6V3Z" strokeLinejoin="round" />
      <path d="M14 3v4h4" strokeLinejoin="round" />
      <path d="M12 11v4" strokeLinecap="round" />
      <circle cx="12" cy="17.8" r="0.6" fill="currentColor" />
    </svg>
  );
}

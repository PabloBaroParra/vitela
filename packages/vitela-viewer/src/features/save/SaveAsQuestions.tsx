// The two questions Save as can ask once the bytes are made: for a fresh
// click, which the browser wants before it shows its picker, and what to do
// when the file chosen could not be written. Presentational.

import type { ReactNode } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { WarningDialog } from './WarningDialog';

interface ReadyDialogProps {
  readonly onChoose: () => void;
  readonly onCancel: () => void;
}

export function ReadyDialog({ onChoose, onCancel }: ReadyDialogProps) {
  const t = useT();
  return (
    <SaveAsQuestion
      title={t('save.asReadyTitle')}
      onCancel={onCancel}
      actions={
        <>
          <button type="button" onClick={onCancel}>
            {t('common.cancel')}
          </button>
          <button type="button" autoFocus className="button--primary" onClick={onChoose}>
            {t('save.asChoose')}
          </button>
        </>
      }
    >
      <p>{t('save.asReadyBody')}</p>
    </SaveAsQuestion>
  );
}

interface NotWrittenDialogProps {
  /** The file chosen. */
  readonly name: string;
  readonly onRetry: () => void;
  readonly onSaveCopy: () => void;
  readonly onClose: () => void;
}

export function NotWrittenDialog({ name, onRetry, onSaveCopy, onClose }: NotWrittenDialogProps) {
  const t = useT();
  return (
    <SaveAsQuestion
      title={t('save.asNotWrittenTitle', { name })}
      onCancel={onClose}
      actions={
        <>
          <button type="button" onClick={onClose}>
            {t('common.close')}
          </button>
          <button type="button" onClick={onSaveCopy}>
            {t('save.saveCopy')}
          </button>
          <button type="button" autoFocus className="button--primary" onClick={onRetry}>
            {t('save.asRetry')}
          </button>
        </>
      }
    >
      <p>{t('save.asNotWrittenBody')}</p>
      <p className="dialog__hint">{t('save.asNotWrittenHint')}</p>
    </SaveAsQuestion>
  );
}

interface SaveAsQuestionProps {
  readonly title: string;
  readonly children: ReactNode;
  readonly actions: ReactNode;
  readonly onCancel: () => void;
}

const SaveAsQuestion = (props: SaveAsQuestionProps) => <WarningDialog icon={<Icon name="save" size={22} />} {...props} />;

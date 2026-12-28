// Asks what to do about saving a signed document: cancel, save a copy (the
// opened file stays as it is), or save over it anyway. For Save as, only
// whether to go on: any file may be chosen next, the signed one included. Presentational: it
// reports the answer. The wording follows the other shells'
// `write-signature-*` strings, shortened to one statement and one hint.

import { useT } from '../../i18n/LocaleContext';
import { WarningDialog } from './WarningDialog';

interface SignatureDialogProps {
  /** The save is already a copy: the dialog must not offer anything that writes over the opened file. */
  readonly forCopy: boolean;
  /** Save as was asked: go on to choose a file. The only answer offered besides Cancel. */
  readonly onSaveAs?: () => void;
  /** Save over the opened file, breaking the signature. */
  readonly onSaveAnyway: () => void;
  /** Save to a new file; the opened one, and its signature, are untouched. */
  readonly onSaveCopy: () => void;
  readonly onCancel: () => void;
}

export function SignatureDialog({ forCopy, onSaveAs, onSaveAnyway, onSaveCopy, onCancel }: SignatureDialogProps) {
  const t = useT();
  return (
    <WarningDialog
      icon={<SignatureIcon />}
      title={t('save.signatureTitle')}
      onCancel={onCancel}
      actions={
        <>
          {/* Cancel takes the focus: the safe answer is the default one. */}
          <button type="button" autoFocus onClick={onCancel}>
            {t('common.cancel')}
          </button>
          {onSaveAs ? (
            <button type="button" className="button--primary" onClick={onSaveAs}>
              {t('save.asAnyway')}
            </button>
          ) : forCopy ? (
            <button type="button" className="button--primary" onClick={onSaveCopy}>
              {t('save.saveCopyAnyway')}
            </button>
          ) : (
            <>
              <button type="button" onClick={onSaveCopy}>
                {t('save.saveCopy')}
              </button>
              <button type="button" className="button--primary" onClick={onSaveAnyway}>
                {t('save.saveAnyway')}
              </button>
            </>
          )}
        </>
      }
    >
      <p>{t(onSaveAs ? 'save.asSignatureBody' : 'save.signatureBody')}</p>
      <p className="dialog__hint">
        {t(onSaveAs ? 'save.asSignatureHint' : forCopy ? 'save.signatureHintCopy' : 'save.signatureHint')}
      </p>
    </WarningDialog>
  );
}

function SignatureIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.75">
      <path d="M12 3 4.5 6v5.5c0 4.5 3.2 8.2 7.5 9.5 4.3-1.3 7.5-5 7.5-9.5V6L12 3Z" strokeLinejoin="round" />
      <path d="M12 8.5v4.5" strokeLinecap="round" />
      <circle cx="12" cy="16" r="0.6" fill="currentColor" />
    </svg>
  );
}

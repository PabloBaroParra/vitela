// Flatten annotations: one confirmation, saying in a line what is not
// flattened and, for a signed file, that its signature will not verify in the
// copy. A document that cannot be flattened says why and offers only Cancel.
// Presentational: the answers are the caller's. (Compress's dialog styles.)

import { useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ModalShell } from '../annotations/ModalShell';

interface FlattenDialogProps {
  /** Why the annotations cannot be flattened, as a sentence; `null` when they can. */
  readonly refusal: string | null;
  readonly signed: boolean;
  readonly onFlatten: () => void;
  readonly onCancel: () => void;
}

export function FlattenDialog({ refusal, signed, onFlatten, onCancel }: FlattenDialogProps) {
  const t = useT();
  const accept = useRef<HTMLButtonElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const refused = refusal !== null;

  return (
    <ModalShell title={t('flatten.dialogTitle')} className="compress-dialog" field={refused ? cancel : accept} onCancel={onCancel}>
      {(heading) => (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (!refused) onFlatten();
          }}
        >
          {heading}
          {refused && (
            <p className="compress-dialog__refusal" role="alert">
              {refusal}
            </p>
          )}
          <p className="compress-dialog__detail">{t('flatten.detail')}</p>
          <p className="compress-dialog__detail">{t('flatten.kept')}</p>
          {signed && <p className="compress-dialog__signed">{t('flatten.signed')}</p>}
          <div className="dialog__actions">
            <button ref={cancel} type="button" onClick={onCancel}>
              {t('common.cancel')}
            </button>
            <button ref={accept} type="submit" className="button--primary" disabled={refused}>
              {t('flatten.accept')}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  );
}

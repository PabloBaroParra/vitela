// The signature pad (T-269): a modal with a canvas to draw on with a mouse,
// a pen or a finger, and Clear, Cancel and Use — plus "Use last signature"
// once one was drawn this session. Escape cancels. Presentational: the ink
// is the dialog's own until Use hands the strokes over (`useSignaturePad`);
// what becomes of them is the caller's (`useSignature`).
//
// The pad takes the focus (programmatically only: there is nothing to do on
// it with keys), so Tab goes on to the buttons. A keyboard user stamps a
// signature from a file with Image, or reuses the last one.

import { useId } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ModalShell } from './ModalShell';
import type { Stroke } from './signature';
import { useSignaturePad, PAD_HEIGHT, PAD_WIDTH } from './useSignaturePad';
import { SIGNATURE_STROKE_WIDTH } from './useSignature';

interface SignatureDialogProps {
  /** A signature was drawn earlier this session: offer it again. */
  readonly hasLast: boolean;
  /** The signature is being made: the buttons wait and the dialog cannot be cancelled. */
  readonly busy: boolean;
  readonly onUse: (strokes: readonly Stroke[]) => void;
  readonly onUseLast: () => void;
  readonly onCancel: () => void;
}

export function SignatureDialog({ hasLast, busy, onUse, onUseLast, onCancel }: SignatureDialogProps) {
  const t = useT();
  const pad = useSignaturePad(SIGNATURE_STROKE_WIDTH, !busy);
  const hintId = useId();
  return (
    <ModalShell title={t('annotations.signatureTitle')} className="signature-dialog" busy={busy} field={pad.canvas} onCancel={onCancel}>
      {(heading) => (
        <>
          {heading}
          <canvas
            ref={pad.canvas}
            className="signature-dialog__pad"
            width={PAD_WIDTH}
            height={PAD_HEIGHT}
            role="img"
            aria-label={t('annotations.signaturePad')}
            aria-describedby={hintId}
            tabIndex={-1}
            {...pad.handlers}
          />
          <p id={hintId} className="signature-dialog__hint">
            {t('annotations.signatureHint')}
          </p>
          <div className="dialog__actions">
            <button type="button" onClick={pad.clear} disabled={busy || pad.strokes.length === 0}>
              {t('annotations.signatureClear')}
            </button>
            {hasLast && (
              <button type="button" onClick={onUseLast} disabled={busy}>
                {t('annotations.signatureUseLast')}
              </button>
            )}
            <button type="button" onClick={onCancel} disabled={busy}>
              {t('common.cancel')}
            </button>
            <button
              type="button"
              className="button--primary"
              onClick={() => onUse(pad.strokes)}
              disabled={busy || !pad.inked}
            >
              {t('annotations.signatureUse')}
            </button>
          </div>
        </>
      )}
    </ModalShell>
  );
}

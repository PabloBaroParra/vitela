// Sign with a certificate: pick the .pfx/.p12 file, type its password, and
// optionally say why and where. The password lives only in its field — never
// in React state — and leaves it through `onUnlock`, after which the field is
// emptied at once, so a wrong one has to be typed again and nothing outlives
// the dialog. A document that cannot be signed says why and offers only
// Cancel. Presentational: the answers are the caller's.

import { useId, useLayoutEffect, useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ModalShell } from '../annotations/ModalShell';
import type { CertificateRequest } from './useCertificateSigning';

interface CertificateDialogProps {
  /** Why the document cannot be signed, as a sentence; `null` when it can. */
  readonly refusal: string | null;
  /** Why the last unlock failed, as a sentence. */
  readonly error: string | null;
  /** The certificate is with the core: nothing can be changed or cancelled. */
  readonly running: boolean;
  /** The document has unsaved edits, which the signed file will include. */
  readonly pendingEdits: boolean;
  readonly onUnlock: (request: CertificateRequest) => void;
  readonly onCancel: () => void;
}

export function CertificateDialog({ refusal, error, running, pendingEdits, onUnlock, onCancel }: CertificateDialogProps) {
  const t = useT();
  const fileField = useRef<HTMLInputElement>(null);
  const passwordField = useRef<HTMLInputElement>(null);
  const reasonField = useRef<HTMLInputElement>(null);
  const locationField = useRef<HTMLInputElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const errorId = useId();
  const refused = refusal !== null;

  // What was typed does not outlive the dialog.
  useLayoutEffect(() => {
    const password = passwordField.current;
    return () => {
      if (password) password.value = '';
    };
  }, []);

  const describedBy = error !== null ? errorId : undefined;

  return (
    <ModalShell
      title={t('certificate.dialogTitle')}
      className="certificate-dialog"
      busy={running}
      field={refused ? cancel : fileField}
      onCancel={onCancel}
    >
      {(heading) => (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (refused || running) return;
            const password = passwordField.current;
            const request: CertificateRequest = {
              file: fileField.current?.files?.[0] ?? null,
              password: password?.value ?? '',
              reason: reasonField.current?.value ?? '',
              location: locationField.current?.value ?? '',
            };
            // Used once: a wrong password is typed again.
            if (password) password.value = '';
            onUnlock(request);
          }}
        >
          {heading}
          {refused && (
            <p className="certificate-dialog__refusal" role="alert">
              {refusal}
            </p>
          )}
          <label className="certificate-dialog__field">
            {t('certificate.fileLabel')}
            <input
              ref={fileField}
              type="file"
              accept=".pfx,.p12,application/x-pkcs12"
              disabled={refused || running}
              aria-describedby={describedBy}
            />
          </label>
          <label className="certificate-dialog__field">
            {t('certificate.passwordLabel')}
            <input
              ref={passwordField}
              type="password"
              autoComplete="off"
              spellCheck={false}
              disabled={refused}
              readOnly={running}
              aria-invalid={error !== null}
              aria-describedby={describedBy}
            />
          </label>
          <label className="certificate-dialog__field">
            {t('certificate.reasonLabel')}
            <input ref={reasonField} type="text" autoComplete="off" disabled={refused} readOnly={running} />
          </label>
          <label className="certificate-dialog__field">
            {t('certificate.locationLabel')}
            <input ref={locationField} type="text" autoComplete="off" disabled={refused} readOnly={running} />
          </label>
          <p className="certificate-dialog__detail">{t('certificate.detail')}</p>
          {pendingEdits && !refused && <p className="certificate-dialog__detail">{t('certificate.pendingEdits')}</p>}
          {error !== null && (
            <p id={errorId} className="certificate-dialog__error" role="alert">
              {error}
            </p>
          )}
          <div className="dialog__actions">
            <button ref={cancel} type="button" onClick={onCancel} disabled={running}>
              {t('common.cancel')}
            </button>
            <button type="submit" className="button--primary" disabled={refused} aria-disabled={running}>
              {running ? t('certificate.unlocking') : t('certificate.unlock')}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  );
}

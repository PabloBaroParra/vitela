// Remove password: one confirmation. A document opened with its permissions
// password needs nothing typed; one opened with its open password, or with
// none, asks for the permissions password here, and the core checks it —
// a wrong one is said under the field, which keeps what was typed. The
// password stays in this field's own value — never in React state — and
// leaves it only through `onUnprotect`; the field is emptied when the dialog
// goes. A signed file says so here and the button reads "Remove anyway", so
// confirming is the consent; a document whose password cannot be removed
// says why and offers only Cancel. Presentational: the answers are the
// caller's.

import { useId, useLayoutEffect, useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ModalShell } from '../annotations/ModalShell';

interface UnprotectDialogProps {
  /** Why the password cannot be removed, as a sentence; `null` when it can. */
  readonly refusal: string | null;
  /** Ask for the permissions password: the document was not opened with it. */
  readonly needsPassword: boolean;
  readonly signaturesWillBreak: boolean;
  /** The core's refusal of the last permissions password sent, as a sentence. */
  readonly error: string | null;
  /** The core is writing the copy: nothing can be changed or cancelled. */
  readonly running: boolean;
  /** The permissions password typed, or `null` when none was asked for. */
  readonly onUnprotect: (permissionsPassword: string | null) => void;
  readonly onCancel: () => void;
}

export function UnprotectDialog({
  refusal,
  needsPassword,
  signaturesWillBreak,
  error,
  running,
  onUnprotect,
  onCancel,
}: UnprotectDialogProps) {
  const t = useT();
  const accept = useRef<HTMLButtonElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const password = useRef<HTMLInputElement>(null);
  const errorId = useId();
  const refused = refusal !== null;
  const asking = needsPassword && !refused;

  // What was typed does not outlive the dialog.
  useLayoutEffect(() => {
    const field = password.current;
    return () => {
      if (field) field.value = '';
    };
  }, []);

  // A refused password: back to the field (the button clicked had the focus),
  // what was typed selected for retyping.
  useLayoutEffect(() => {
    if (error === null) return;
    password.current?.focus();
    password.current?.select();
  }, [error]);

  return (
    <ModalShell
      title={t('protect.unprotectDialogTitle')}
      className="protect-dialog"
      busy={running}
      field={refused ? cancel : asking ? password : accept}
      onCancel={onCancel}
    >
      {(heading) => (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (refused || running) return;
            onUnprotect(asking ? (password.current?.value ?? '') : null);
          }}
        >
          {heading}
          {refused && (
            <p className="protect-dialog__refusal" role="alert">
              {refusal}
            </p>
          )}
          {asking && <p className="protect-dialog__detail">{t('protect.unprotectAskPermissions')}</p>}
          {asking && (
            <label className="protect-dialog__field">
              {t('protect.permissionsLabel')}
              <input
                ref={password}
                type="password"
                autoComplete="off"
                spellCheck={false}
                readOnly={running}
                aria-invalid={error !== null}
                aria-describedby={error !== null ? errorId : undefined}
              />
            </label>
          )}
          <p className="protect-dialog__detail">{t('protect.unprotectDetail')}</p>
          {signaturesWillBreak && <p className="protect-dialog__signed">{t('protect.unprotectSigned')}</p>}
          {error !== null && (
            <p id={errorId} className="protect-dialog__error" role="alert">
              {error}
            </p>
          )}
          <div className="dialog__actions">
            <button ref={cancel} type="button" onClick={onCancel} disabled={running}>
              {t('common.cancel')}
            </button>
            <button ref={accept} type="submit" className="button--primary" disabled={refused} aria-disabled={running}>
              {running
                ? t('protect.unprotecting')
                : signaturesWillBreak
                  ? t('protect.unprotectAcceptAnyway')
                  : t('protect.unprotectAccept')}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  );
}

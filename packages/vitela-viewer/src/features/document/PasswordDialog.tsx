// Asks for the password of an encrypted PDF — the one being opened, or one
// being added to it (`action`). Presentational: it reports the password or
// the cancel. A native modal <dialog> keeps focus inside it and
// makes the rest of the page inert; Escape fires `cancel`.

import { useEffect, useId, useRef, type FormEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';

interface PasswordDialogProps {
  readonly name: string;
  /** The last password tried did not open the document. */
  readonly wrong: boolean;
  readonly checking: boolean;
  readonly onSubmit: (password: string) => void;
  readonly onCancel: () => void;
  /** What the password is for: opening the PDF (the default) or adding its pages. */
  readonly action?: 'open' | 'add';
}

const WORDING = {
  open: { prompt: 'document.passwordToOpen', submit: 'document.passwordOpen', checking: 'document.passwordOpening' },
  add: { prompt: 'document.passwordToAdd', submit: 'document.passwordAdd', checking: 'document.passwordAdding' },
} as const;

export function PasswordDialog({ name, wrong, checking, onSubmit, onCancel, action = 'open' }: PasswordDialogProps) {
  const t = useT();
  const wording = WORDING[action];
  const dialog = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const titleId = useId();
  const errorId = useId();

  useEffect(() => {
    const element = dialog.current;
    if (!element) return;
    if (!element.open) element.showModal();
    return () => element.close();
  }, []);

  // After a wrong password, select it so typing replaces it.
  useEffect(() => {
    if (wrong && !checking) input.current?.select();
  }, [wrong, checking]);

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!checking) onSubmit(input.current?.value ?? '');
  };

  return (
    <dialog
      ref={dialog}
      className="password-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        // The parent unmounts the dialog; do not let the browser close it first.
        event.preventDefault();
        onCancel();
      }}
    >
      <form method="dialog" onSubmit={submit}>
        <h2 id={titleId} className="password-dialog__title">
          {t('document.passwordTitle')}
        </h2>
        <p>{t(wording.prompt, { name })}</p>
        <label className="password-dialog__field">
          {t('document.passwordLabel')}
          <input
            ref={input}
            type="password"
            name="password"
            autoComplete="off"
            autoFocus
            aria-invalid={wrong}
            aria-describedby={wrong ? errorId : undefined}
          />
        </label>
        {wrong && !checking && (
          <p id={errorId} className="password-dialog__error" role="alert">
            {t('document.passwordWrong')}
          </p>
        )}
        <div className="password-dialog__actions">
          <button type="button" onClick={onCancel}>
            {t('common.cancel')}
          </button>
          <button type="submit" className="button--primary" disabled={checking}>
            {t(checking ? wording.checking : wording.submit)}
          </button>
        </div>
      </form>
    </dialog>
  );
}

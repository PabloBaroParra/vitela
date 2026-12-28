// Asks for a file name where the browser has no "save as" picker (Firefox,
// Safari): the file is then a download, and the dialog says so.
// Presentational: it reports the name, made one a file system takes.

import { useId, useLayoutEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ModalShell } from '../annotations/ModalShell';
import { pdfFileName } from './fileName';

interface SaveAsDialogProps {
  /** The open document's name, offered to type over. */
  readonly documentName: string;
  readonly onSave: (name: string) => void;
  readonly onCancel: () => void;
}

export function SaveAsDialog({ documentName, onSave, onCancel }: SaveAsDialogProps) {
  const t = useT();
  const field = useRef<HTMLInputElement>(null);
  const [nameless, setNameless] = useState(false);
  const hintId = useId();
  const errorId = useId();
  const suggested = pdfFileName(documentName) ?? 'document.pdf';

  // Typing replaces the name and keeps the extension.
  useLayoutEffect(() => field.current?.setSelectionRange(0, suggested.length - '.pdf'.length), [suggested]);

  return (
    <ModalShell title={t('save.asTitle')} className="save-as-dialog" field={field} onCancel={onCancel}>
      {(heading) => (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            const name = pdfFileName(field.current?.value ?? '');
            if (name !== null) return onSave(name);
            setNameless(true);
            field.current?.focus();
          }}
        >
          {heading}
          <label className="save-as-dialog__field">
            {t('save.asName')}
            <input
              ref={field}
              type="text"
              defaultValue={suggested}
              autoComplete="off"
              spellCheck={false}
              aria-invalid={nameless}
              aria-describedby={nameless ? `${errorId} ${hintId}` : hintId}
              onInput={() => setNameless(false)}
            />
          </label>
          {nameless && (
            <p id={errorId} className="save-as-dialog__error" role="alert">
              {t('save.asNameless')}
            </p>
          )}
          <p id={hintId} className="save-as-dialog__hint">
            {t('save.asHint')}
          </p>
          <div className="dialog__actions">
            <button type="button" onClick={onCancel}>
              {t('common.cancel')}
            </button>
            <button type="submit" className="button--primary">
              {t('save.asDownload')}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  );
}
